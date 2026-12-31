//! Group decisions ([`axioval_engine::template::Decision::Unique`],
//! [`axioval_engine::template::Decision::Consistent`],
//! [`axioval_engine::template::Decision::Conforms`]): each object's stated
//! values compared with those of the other objects of its group.

use axioval_ir::wording::Listed as _;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use axioval_engine::template::{Conformance, Consistent, ConsistentMessages, Unique};
use axioval_engine::{CapabilityEvaluation, CompiledRule, RuleContext};
use axioval_ir::contract::{Expression, ParameterValue, ScalarValue, Selector};
use axioval_ir::{
    Evidence, NotEvaluatedReason, Object, ObjectId, PropertyValue, QuantityDimension,
};

use super::{Constant, Outcome, Plan, Read, read_values, render};
use crate::expression_leaves::ObjectLeaves;
use crate::selection::{Selection, select_shared, selector_matches};
use crate::support::{
    Parameters, PropertyRef, bound_label, cites, display, distinct_values, finding, number_bounds,
    resolve, scope_key, undefined, value_key,
};

use crate::value_classes::{Class, Nearest, Others, classes_by, is_measured};

/// An object holding a value: the object, the value, its evidence.
type Holder<'a> = (&'a Object, PropertyValue, Vec<Evidence>);

/// A number: its comparison domain as a key and as a dimension, and the
/// interval it lies in.
type Number = (String, Option<QuantityDimension>, (f64, f64));

/// The numbers of one group and domain, each with its holder and the key it
/// has where all of them are stated exactly.
type Numbers<'a> = (
    Option<QuantityDimension>,
    Vec<(Holder<'a>, (f64, f64), Option<String>)>,
);

/// A boolean parameter of the plan (or its default), false where unstated.
fn flag(plan: &Plan<'_>, name: &str) -> bool {
    match plan.constants.get(name) {
        Some(Constant::Scalar(ScalarValue::Boolean { value })) => *value,
        _ => false,
    }
}

/// A number's comparison domain (unit-less, or one quantity dimension) and
/// the interval it lies in, in SI for a quantity; `None` for anything that is
/// not a number.
fn numeric(value: &PropertyValue) -> Option<Result<Number, String>> {
    if matches!(value, PropertyValue::Integer(_)) && number_bounds(value).is_none() {
        return Some(Err(
            "integer cannot be represented exactly as a decimal".into()
        ));
    }
    number_bounds(value)
        .map(|(lower, upper, dimension)| Ok((domain(dimension), dimension, (lower, upper))))
}

/// A comparison domain as a key: unit-less, or one quantity dimension.
fn domain(dimension: Option<QuantityDimension>) -> String {
    dimension.map_or_else(
        || "number".to_owned(),
        |dimension| format!("quantity:{}", dimension.unit_symbol()),
    )
}

/// Runs a form deciding each object against its group.
#[allow(clippy::too_many_lines)]
pub(super) fn run(
    plan: &Plan<'_>,
    value: &'static str,
    unique: &Unique,
    context: &RuleContext<'_>,
    rule: &CompiledRule,
) -> CapabilityEvaluation {
    let decision = &plan.form.decision;
    let across = flag(plan, unique.across);
    let trim = flag(plan, unique.trim);
    let case_sensitive = flag(plan, unique.case_sensitive);
    let require = flag(plan, unique.require);
    // Checked by the declaration (`Check::Tolerance`).
    let tolerance = Parameters(rule).tolerance().unwrap_or_default();
    let traversal = Parameters(rule).traversal().ok().flatten();
    let (selected, mut evaluation) = select_shared(context, &rule.selector);
    // (group, value) -> objects holding it.
    let mut holders: BTreeMap<(String, String), Vec<Holder<'_>>> = BTreeMap::new();
    // (group, domain) -> numbers, compared pair by pair under a tolerance and
    // where one is known only within bounds or measured from geometry.
    let mut numbers: BTreeMap<(String, String), Numbers<'_>> = BTreeMap::new();
    let geometry = super::of_geometry(plan, value);
    for object in selected {
        let _on = axioval_engine::progress::subject(&object.id);
        let mut leaves = ObjectLeaves::new(context, object, Some(&rule.parameters));
        let mut read = Read::default();
        match read_values(
            plan,
            plan.values(),
            &|name| super::judges_stated(decision, name),
            context,
            object,
            &mut leaves,
            &mut read,
        ) {
            None => {}
            Some(Outcome::Open(reason, message)) => {
                evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                continue;
            }
            Some(Outcome::Finding {
                message, evidence, ..
            }) => {
                evaluation.push_finding(finding(rule, &object.id, message, evidence, vec![]));
                continue;
            }
            Some(Outcome::Passed | Outcome::Placed(..)) => continue,
        }
        let stated = read.stated.get(value).cloned().flatten();
        if undefined(stated.as_ref()) {
            if require {
                evaluation.push_finding(finding(
                    rule,
                    &object.id,
                    render(plan, &read, unique.missing),
                    read.evidence,
                    vec![],
                ));
            }
            continue;
        }
        let (group, mut evidence) = match scope_key(context, traversal.as_ref(), across, object) {
            Ok(group) => group,
            Err((reason, message)) => {
                evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                continue;
            }
        };
        evidence.extend(read.evidence);
        let stated = stated.expect("an undefined value was handled above");
        let number = numeric(&stated);
        let key = value_key(&stated, trim, case_sensitive);
        let holder = (object, stated, evidence);
        match number {
            // Compared exactly, an integer no decimal states is its own key.
            Some(Err(message)) if !tolerance.is_exact() => evaluation.push_object_not_evaluated(
                object.id.clone(),
                NotEvaluatedReason::InvalidEvidence,
                message,
            ),
            None | Some(Err(_)) => holders.entry((group, key)).or_default().push(holder),
            Some(Ok((domain, dimension, bounds))) => {
                let key = if tolerance.is_exact() {
                    Some(key)
                } else if tolerance.rounds() {
                    // Rounding is transitive: the rounded value is the key.
                    Some(format!("{domain}:{}", tolerance.round(bounds.0)))
                } else {
                    None
                };
                numbers
                    .entry((group, domain))
                    .or_insert_with(|| (dimension, Vec::new()))
                    .1
                    .push((holder, bounds, key));
            }
        }
    }
    let suffix = tolerance.suffix();
    let mut near = Vec::new();
    for ((group, _), (dimension, members)) in numbers {
        let keyed = !geometry
            && members
                .iter()
                .all(|((_, stated, _), _, key)| key.is_some() && !is_measured(stated));
        if keyed {
            for (holder, _, key) in members {
                holders
                    .entry((group.clone(), key.unwrap_or_default()))
                    .or_default()
                    .push(holder);
            }
        } else {
            near.push((dimension, members));
        }
    }
    let words = (plan, rule, value, unique, suffix.as_str());
    for mut group in holders.into_values() {
        // All share one value: the first, which every other one cites first,
        // cites them all.
        group.sort_by(|one, other| one.0.id.cmp(&other.0.id));
        let all = group.len();
        let near = |at: usize| Nearest {
            surely: Others {
                count: all - 1,
                first: (0..all)
                    .filter(|other| *other != at)
                    .take(cites(at == 0))
                    .collect(),
            },
            possibly: Others::default(),
        };
        report(words, &group, near, &mut evaluation);
    }
    for (dimension, members) in near {
        let (group, bounds): (Vec<_>, Vec<_>) = members
            .into_iter()
            .map(|(holder, bounds, _)| (holder, bounds))
            .unzip();
        let found = crate::value_classes::nearest(&bounds, dimension, tolerance, geometry);
        report(words, &group, |at| found[at].clone(), &mut evaluation);
    }
    evaluation
}

/// Reports each holder that is `near` another one of its group, counting
/// exactly those: every other one for an equal key, and for numbers compared
/// pair by pair the ones equal to this holder's own value. It relates the
/// ones `near` lists. One that only may
/// be is open, naming those it may be.
fn report(
    (plan, rule, value, unique, suffix): (&Plan<'_>, &CompiledRule, &'static str, &Unique, &str),
    group: &[Holder<'_>],
    near: impl Fn(usize) -> Nearest,
    evaluation: &mut CapabilityEvaluation,
) {
    for (index, (object, stated, own)) in group.iter().enumerate() {
        let near = near(index);
        let mut read = Read::default();
        if near.surely.count == 0 {
            if near.possibly.count > 0 {
                read.stated.insert(value, Some(stated.clone()));
                read.named.insert(
                    "objects",
                    crate::unique_value::objects(
                        near.possibly.count,
                        near.possibly
                            .first
                            .iter()
                            .map(|other| (&group[*other].0.id, &group[*other].1)),
                    ),
                );
                evaluation.push_object_not_evaluated(
                    object.id.clone(),
                    NotEvaluatedReason::IncompleteEvidence,
                    render(plan, &read, unique.overlaps),
                );
            }
            continue;
        }
        let cited = near.surely.first.iter().map(|other| &group[*other]);
        let evidence = own
            .iter()
            .chain(cited.clone().flat_map(|(_, _, evidence)| evidence))
            .cloned()
            .collect();
        let related = std::iter::once(object.id.clone())
            .chain(cited.map(|(other, _, _)| other.id.clone()))
            .collect();
        read.stated.insert(value, Some(stated.clone()));
        read.named.insert("others", near.surely.count.to_string());
        read.named.insert("tolerance:suffix", suffix.to_owned());
        evaluation.push_finding(finding(
            rule,
            &object.id,
            render(plan, &read, plan.form.fail),
            evidence,
            related,
        ));
    }
}

/// A declared tolerance on the numeric values of a [`Consistent`] group.
#[derive(Clone, Copy)]
enum Spread {
    /// Applies to numbers, and to quantities in SI units.
    Number(f64),
    /// Applies to quantities of its dimension only, in SI units.
    Quantity(f64, QuantityDimension),
}

impl Spread {
    /// The rule's tolerance, where it declares one.
    fn of(plan: &Plan<'_>, consistent: &Consistent) -> Option<Self> {
        match (
            plan.constants.get(consistent.tolerance),
            plan.constants.get(consistent.tolerance_quantity),
        ) {
            (Some(Constant::Scalar(ScalarValue::Number { value })), _) => {
                Some(Self::Number(*value))
            }
            (_, Some(Constant::Quantity(value, dimension))) => {
                Some(Self::Quantity(*value, *dimension))
            }
            _ => None,
        }
    }

    fn amount(self) -> f64 {
        match self {
            Self::Number(amount) | Self::Quantity(amount, _) => amount,
        }
    }

    fn shown(self) -> String {
        match self {
            Self::Number(amount) => amount.to_string(),
            Self::Quantity(amount, dimension) => {
                axioval_ir::wording::quantity(amount, dimension.unit_symbol())
            }
        }
    }

    /// The numeric domain and interval of `value`; `None` for a value
    /// compared exactly, the message naming why where the tolerance cannot
    /// apply.
    fn span(
        self,
        value: &PropertyValue,
        messages: &ConsistentMessages,
    ) -> Option<Result<(String, f64, f64), &'static str>> {
        let (dimension, lower, upper) = match value {
            PropertyValue::Integer(number) => match crate::support::exact_f64(*number) {
                Some(number) => (None, number, number),
                None => return Some(Err(messages.inexact)),
            },
            PropertyValue::Decimal(number) => (None, *number, *number),
            PropertyValue::Quantity { value, dimension } => (Some(*dimension), *value, *value),
            PropertyValue::Measured {
                lower,
                upper,
                dimension,
            } => (*dimension, *lower, *upper),
            _ => return None,
        };
        if let Self::Quantity(_, wanted) = self
            && dimension != Some(wanted)
        {
            return Some(Err(messages.inapplicable));
        }
        if !(lower.is_finite() && upper.is_finite() && lower <= upper) {
            return Some(Err(messages.not_finite));
        }
        let domain = dimension.map_or_else(
            || "number".to_owned(),
            |dimension| format!("quantity:{}", dimension.unit_symbol()),
        );
        Some(Ok((domain, lower, upper)))
    }
}

/// The group key of objects whose key is absent, `null` or blank. Real
/// keys carry a `text:` or `value:` prefix, so this cannot collide.
const NO_KEY: &str = "no key";

/// One object of a [`Consistent`] group.
struct Member<'a> {
    object: &'a Object,
    /// The value's class: its exact key, or with a tolerance its numeric
    /// domain.
    class: String,
    stated: Option<PropertyValue>,
    /// With a tolerance, the interval a numeric value lies in.
    span: Option<(f64, f64)>,
    evidence: Vec<Evidence>,
}

/// A [`Consistent`] group: the key as the first object stated it (`None`
/// without one) and its members.
type Group<'a> = (Option<PropertyValue>, Vec<Member<'a>>);

/// An object grouped by a key: its scope and kind, the key it states (`None`
/// without one), its exact key and the member.
type Keyed<'a> = ((String, String), Option<PropertyValue>, String, Member<'a>);

/// How a [`Consistent`] decision words one member of a group: the names it
/// reads, each object's stated key and value, and its message parts.
struct Words<'p, 't> {
    plan: &'p Plan<'t>,
    names: (&'static str, &'static str),
    messages: &'p ConsistentMessages,
    spread: Option<Spread>,
}

impl Words<'_, '_> {
    /// What the messages read of `member` in the group keyed `key`.
    fn read(&self, key: Option<&PropertyValue>, member: &Member<'_>) -> Read {
        let mut read = Read::default();
        read.stated.insert(self.names.0, key.cloned());
        read.stated.insert(self.names.1, member.stated.clone());
        if let Some(spread) = self.spread {
            read.named.insert("spread", spread.shown());
        }
        let objects = render(
            self.plan,
            &read,
            if key.is_some() {
                self.messages.keyed
            } else {
                self.messages.unkeyed
            },
        );
        read.named.insert("objects", objects);
        read
    }
}

/// Runs a form deciding whether the objects sharing a key share a value.
#[allow(clippy::too_many_lines)]
pub(super) fn consistent(
    plan: &Plan<'_>,
    (key, value): (&'static str, &'static str),
    consistent: &Consistent,
    context: &RuleContext<'_>,
    rule: &CompiledRule,
) -> CapabilityEvaluation {
    let decision = &plan.form.decision;
    let messages = &consistent.messages;
    let across = flag(plan, consistent.across);
    let case_sensitive = flag(plan, consistent.case_sensitive);
    let same_kind = flag(plan, consistent.same_kind);
    let spread = Spread::of(plan, consistent);
    // Checked by the declaration (`Check::Traversal`).
    let traversal = Parameters(rule).traversal().ok().flatten();
    let (selected, mut evaluation) = select_shared(context, &rule.selector);
    let mut keyed: Vec<Keyed<'_>> = Vec::new();
    for object in selected {
        let _on = axioval_engine::progress::subject(&object.id);
        let mut leaves = ObjectLeaves::new(context, object, Some(&rule.parameters));
        let mut read = Read::default();
        match read_values(
            plan,
            plan.values(),
            &|name| super::judges_stated(decision, name),
            context,
            object,
            &mut leaves,
            &mut read,
        ) {
            None => {}
            Some(Outcome::Open(reason, message)) => {
                evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                continue;
            }
            Some(Outcome::Finding {
                message, evidence, ..
            }) => {
                evaluation.push_finding(finding(rule, &object.id, message, evidence, vec![]));
                continue;
            }
            Some(Outcome::Passed | Outcome::Placed(..)) => continue,
        }
        let (scope, mut evidence) = match scope_key(context, traversal.as_ref(), across, object) {
            Ok(scope) => scope,
            Err((reason, message)) => {
                evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                continue;
            }
        };
        evidence.append(&mut read.evidence);
        let kind = if same_kind {
            object.kind().to_ascii_lowercase()
        } else {
            String::new()
        };
        let found_key = read
            .stated
            .get(key)
            .cloned()
            .flatten()
            .filter(|held| !undefined(Some(held)));
        let stated = read.stated.get(value).cloned().flatten();
        let numeric = spread.and_then(|spread| spread.span(stated.as_ref()?, messages));
        let (class, span) = match numeric {
            Some(Ok((domain, lower, upper))) => (format!("numeric:{domain}"), Some((lower, upper))),
            Some(Err(message)) => {
                if let Some(spread) = spread {
                    read.named.insert("spread", spread.shown());
                }
                evaluation.push_object_not_evaluated(
                    object.id.clone(),
                    NotEvaluatedReason::InvalidEvidence,
                    render(plan, &read, message),
                );
                continue;
            }
            None => (
                stated.as_ref().map_or_else(
                    || "absent".to_owned(),
                    |held| value_key(held, true, case_sensitive),
                ),
                None,
            ),
        };
        // Objects without a key form one group of their own, so a missing
        // key is reported only where their values conflict.
        let group_key = found_key.as_ref().map_or_else(
            || NO_KEY.to_owned(),
            |held| value_key(held, true, case_sensitive),
        );
        keyed.push((
            (scope, kind),
            found_key,
            group_key,
            Member {
                object,
                class,
                stated,
                span,
                evidence,
            },
        ));
    }
    // The group of a key known only within bounds is known only where no
    // other key may be the same.
    let classes = classes_by(
        &keyed
            .iter()
            .map(|(scope, held, name, _)| (scope, held.as_ref(), name.as_str()))
            .collect::<Vec<_>>(),
        super::of_geometry(plan, key),
    );
    let mut groups: BTreeMap<(String, String, String), Group<'_>> = BTreeMap::new();
    for (((scope, kind), held, _, member), class) in keyed.into_iter().zip(classes) {
        match class {
            Class::Sure(name) => groups
                .entry((scope, kind, name))
                .or_insert_with(|| (held, Vec::new()))
                .1
                .push(member),
            Class::Open(_) => {
                let mut read = Read::default();
                read.stated.insert(key, held);
                evaluation.push_object_not_evaluated(
                    member.object.id.clone(),
                    NotEvaluatedReason::IncompleteEvidence,
                    render(plan, &read, messages.open_key),
                );
            }
        }
    }
    let words = Words {
        plan,
        names: (key, value),
        messages,
        spread,
    };
    // Measured numbers are no exact keys: without a tolerance they are
    // compared, pair by pair. Even one key may stand for two values where
    // it is an interval.
    let geometry = super::of_geometry(plan, value);
    let bounded = |member: &Member<'_>| {
        spread.is_none() && matches!(member.stated, Some(PropertyValue::Measured { .. }))
    };
    let same = |one: &Member<'_>, other: &Member<'_>| {
        let keys = one.class == other.class;
        if spread.is_some() {
            return Some(keys);
        }
        crate::value_classes::same([one.stated.as_ref(), other.stated.as_ref()], keys, geometry)
    };
    for (shown_key, members) in groups.into_values() {
        let distinct: BTreeSet<&str> = members.iter().map(|m| m.class.as_str()).collect();
        if distinct.len() < 2 && !members.iter().any(bounded) {
            if let (Some(spread), Some(first)) = (spread, members.first())
                && first.span.is_some()
            {
                let unit = first
                    .class
                    .strip_prefix("numeric:quantity:")
                    .map(|unit| message!(" {unit}", unit))
                    .unwrap_or_default();
                let group = Spreading {
                    words: &words,
                    rule,
                    key: shown_key.as_ref(),
                    members: &members,
                    spread,
                    compared: super::compared_by(plan, value),
                    unit: &unit,
                };
                group.judge(&mut evaluation);
            }
            continue;
        }
        // The first member and the first one it differs from: between them
        // they cite the whole group.
        let mut whole: Option<(&ObjectId, &ObjectId)> = None;
        for member in &members {
            let related: Vec<(&Member<'_>, Option<bool>)> = members
                .iter()
                .filter(|other| other.object.id != member.object.id)
                .map(|other| (other, same(member, other)))
                .collect();
            let of = |verdict: Option<bool>| -> Vec<&Member<'_>> {
                related
                    .iter()
                    .filter(|(_, same)| *same == verdict)
                    .map(|(other, _)| *other)
                    .collect()
            };
            // One it surely differs from decides, whatever others may be.
            let (mut others, overlapping) = (of(Some(false)), of(None));
            let open = others.is_empty();
            if open {
                if overlapping.is_empty() {
                    continue;
                }
                others = overlapping;
            }
            // Numbers of one domain are one class under a tolerance; each
            // is still shown.
            let other_values = distinct_values(others.iter().map(|other| {
                let shown = display(other.stated.as_ref());
                let class = if other.span.is_some() {
                    Cow::Owned(shown.clone())
                } else {
                    Cow::Borrowed(other.class.as_str())
                };
                (class, shown)
            }));
            let mut read = words.read(shown_key.as_ref(), member);
            read.named.insert("others", other_values);
            if open {
                evaluation.push_object_not_evaluated(
                    member.object.id.clone(),
                    NotEvaluatedReason::IncompleteEvidence,
                    render(plan, &read, messages.overlaps),
                );
                continue;
            }
            let own = &member.object.id;
            let (first, second) = *whole.get_or_insert_with(|| (own, &others[0].object.id));
            others.truncate(cites(own == first || own == second));
            let evidence = member
                .evidence
                .iter()
                .chain(others.iter().flat_map(|other| &other.evidence))
                .cloned()
                .collect();
            let message = if shown_key.is_some() {
                messages.differs
            } else {
                messages.differs_unkeyed
            };
            evaluation.push_finding(finding(
                rule,
                &member.object.id,
                render(plan, &read, message),
                evidence,
                others.iter().map(|other| other.object.id.clone()).collect(),
            ));
        }
    }
    evaluation
}

/// The median of `values`: the middle one, or the mean of the middle two.
fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    if values.len() % 2 == 1 {
        values[middle]
    } else {
        f64::midpoint(values[middle - 1], values[middle])
    }
}

/// One group of numeric values of one domain under a tolerance.
struct Spreading<'w, 'p, 't, 'a> {
    words: &'w Words<'p, 't>,
    rule: &'w CompiledRule,
    key: Option<&'w PropertyValue>,
    members: &'w [Member<'a>],
    spread: Spread,
    /// What the members state.
    compared: axioval_ir::Compared,
    /// The domain's unit as shown, with a leading space, or empty.
    unit: &'w str,
}

impl Spreading<'_, '_, '_, '_> {
    #[allow(clippy::too_many_lines)]
    fn judge(&self, evaluation: &mut CapabilityEvaluation) {
        let (plan, messages) = (self.words.plan, self.words.messages);
        let spans: Vec<(f64, f64)> = self
            .members
            .iter()
            .map(|member| member.span.expect("a numeric member has a span"))
            .collect();
        let tolerance = self.spread.amount();
        // Binary rounding of decimal inputs and of the difference itself.
        let magnitude = spans
            .iter()
            .flat_map(|(lower, upper)| [lower.abs(), upper.abs()])
            .fold(tolerance, f64::max);
        // Members measured from geometry are each off by their rounding.
        let measured = self.members.iter().find_map(|member| {
            let stated = member
                .stated
                .as_ref()
                .filter(|stated| is_measured(stated))?;
            Some(number_bounds(stated)?.2)
        });
        let slack = 4.0 * f64::EPSILON * magnitude
            + measured.map_or(0.0, |dimension| crate::limits::spread(magnitude, dimension));
        let beyond = |distance: f64| distance > tolerance + slack;
        let lowers = spans.iter().map(|span| span.0);
        let uppers = spans.iter().map(|span| span.1);
        let (least_lower, greatest_lower) = (
            lowers.clone().fold(f64::INFINITY, f64::min),
            lowers.fold(f64::NEG_INFINITY, f64::max),
        );
        let (least_upper, greatest_upper) = (
            uppers.clone().fold(f64::INFINITY, f64::min),
            uppers.fold(f64::NEG_INFINITY, f64::max),
        );
        if !beyond(greatest_upper - least_lower) {
            return;
        }
        if !beyond(greatest_lower - least_upper) {
            for member in self.members {
                evaluation.push_object_not_evaluated(
                    member.object.id.clone(),
                    NotEvaluatedReason::IncompleteEvidence,
                    render(plan, &self.words.read(self.key, member), messages.straddles),
                );
            }
            return;
        }
        let unit = self.unit;
        let median_lower = median(spans.iter().map(|span| span.0).collect());
        let median_upper = median(spans.iter().map(|span| span.1).collect());
        let median = if median_lower.total_cmp(&median_upper).is_eq() {
            axioval_ir::wording::concat(&[&axioval_ir::wording::number_text(median_lower), unit])
        } else {
            message!(
                "{median_lower} to {median_upper}{unit}",
                median_lower,
                median_upper,
                unit
            )
        };
        let mut outliers = Vec::new();
        let mut undecided = Vec::new();
        for (index, (lower, upper)) in spans.iter().enumerate() {
            let least = (lower - median_upper).max(median_lower - upper).max(0.0);
            let greatest = (upper - median_lower).max(median_upper - lower);
            if beyond(least) {
                outliers.push(index);
            } else if beyond(greatest) {
                undecided.push(index);
            }
        }
        let from_median = !(outliers.is_empty() && undecided.is_empty());
        let message = if from_median {
            messages.beyond
        } else {
            // Every value lies within the tolerance of the median, yet the
            // range exceeds it: the members at its ends span it.
            outliers = spans
                .iter()
                .enumerate()
                .filter(|(_, (lower, upper))| {
                    lower.total_cmp(&least_lower).is_eq()
                        || upper.total_cmp(&greatest_upper).is_eq()
                })
                .map(|(index, _)| index)
                .collect();
            messages.at_end
        };
        let range = message!(
            "{least_lower} to {greatest_upper}{unit}",
            least_lower,
            greatest_upper,
            unit
        );
        for &index in &outliers {
            let member = &self.members[index];
            // The first outlier cites the whole group, and every other one
            // cites it.
            let first = &self.members[outliers[0]];
            let others: Vec<&Member<'_>> = std::iter::once(first)
                .chain(
                    self.members
                        .iter()
                        .filter(|other| other.object.id != first.object.id),
                )
                .filter(|other| other.object.id != member.object.id)
                .take(cites(index == outliers[0]))
                .collect();
            let evidence = member
                .evidence
                .iter()
                .chain(others.iter().flat_map(|other| &other.evidence))
                .cloned()
                .collect();
            let mut read = self.words.read(self.key, member);
            read.named.insert("median", median.clone());
            read.named.insert("range", range.clone());
            let mut found = finding(
                self.rule,
                &member.object.id,
                render(plan, &read, message),
                evidence,
                others.iter().map(|other| other.object.id.clone()).collect(),
            );
            // Each lies too far from the median, or two of them from one
            // another, which no one bound says.
            if from_median && let Some(stated) = &member.stated {
                found.comparison = crate::support::held_to(
                    self.compared.clone(),
                    stated,
                    Some((
                        (median_lower - tolerance, median_upper - tolerance),
                        false,
                        None,
                    )),
                    Some((
                        (median_lower + tolerance, median_upper + tolerance),
                        false,
                        None,
                    )),
                );
            }
            evaluation.push_finding(found);
        }
        for index in undecided {
            let member = &self.members[index];
            let mut read = self.words.read(self.key, member);
            read.named.insert("median", median.clone());
            evaluation.push_object_not_evaluated(
                member.object.id.clone(),
                NotEvaluatedReason::IncompleteEvidence,
                render(plan, &read, messages.undecided),
            );
        }
    }
}

/// The key part of an absent, `null` or blank value in a [`Conformance`]
/// combination. Real values carry a `text:` or `value:` prefix, so this
/// cannot collide with one.
const NO_VALUE: &str = "no value";

/// Objects holding one combination of values a [`Conformance`] rejects.
struct Combination {
    shown: String,
    objects: Vec<ObjectId>,
    evidence: Vec<Evidence>,
}

/// Runs a form judging each object by the requirement selector, grouping
/// the objects it rejects by the values the selector consults.
pub(super) fn conforms(
    plan: &Plan<'_>,
    conformance: &Conformance,
    context: &RuleContext<'_>,
    rule: &CompiledRule,
) -> CapabilityEvaluation {
    let Some(Constant::Other(ParameterValue::Selector { value: requirement })) =
        plan.constants.get(conformance.requirement)
    else {
        // The declaration requires it (`Check::Required`).
        return CapabilityEvaluation::default();
    };
    let mut consulted = Vec::new();
    consulted_properties(requirement, &mut consulted);
    let (selected, mut evaluation) = select_shared(context, &rule.selector);
    let mut rejected: BTreeMap<Vec<String>, Combination> = BTreeMap::new();
    for object in selected {
        let _on = axioval_engine::progress::subject(&object.id);
        let mut evidence = Vec::new();
        match selector_matches(context, requirement, object, &mut evidence) {
            Selection::Match => continue,
            Selection::NotEvaluated(reason, why) => {
                evaluation.push_object_not_evaluated(object.id.clone(), reason, why);
                continue;
            }
            Selection::NoMatch => {}
        }
        let answers: Result<Vec<_>, _> = consulted
            .iter()
            .map(|property| resolve(context, object, *property))
            .collect();
        let answers = match answers {
            Ok(answers) if !answers.is_empty() => answers,
            // Nothing to name or group by: the object alone.
            _ => {
                let message = render(plan, &Read::default(), conformance.alone);
                evaluation.push_finding(finding(rule, &object.id, message, evidence, vec![]));
                continue;
            }
        };
        for answer in &answers {
            evidence.extend(answer.evidence());
        }
        if answers.iter().all(|answer| undefined(answer.value())) {
            let names: Vec<String> = consulted
                .iter()
                .map(|property| bound_label(context, object, *property))
                .collect();
            let mut read = Read::default();
            read.named.insert("properties", names.listed(", "));
            let message = render(plan, &read, conformance.no_value);
            evaluation.push_finding(finding(rule, &object.id, message, evidence, vec![]));
            continue;
        }
        let key = answers
            .iter()
            .map(|answer| match answer.value() {
                Some(value) if !undefined(Some(value)) => value_key(value, false, true),
                _ => NO_VALUE.to_owned(),
            })
            .collect();
        let combination = rejected.entry(key).or_insert_with(|| Combination {
            shown: consulted
                .iter()
                .zip(&answers)
                .map(|(property, answer)| {
                    message!(
                        "{property} {answer}",
                        property = bound_label(context, object, *property),
                        answer = display(answer.value())
                    )
                })
                .collect::<Vec<_>>()
                .listed(", "),
            objects: Vec::new(),
            evidence: Vec::new(),
        });
        combination.objects.push(object.id.clone());
        combination.evidence.extend(evidence);
    }
    for combination in rejected.into_values() {
        let mut objects = combination.objects.into_iter();
        if let Some(subject) = objects.next() {
            let mut read = Read::default();
            read.named.insert("values", combination.shown);
            evaluation.push_finding(finding(
                rule,
                &subject,
                render(plan, &read, conformance.unknown),
                combination.evidence,
                objects.collect(),
            ));
        }
    }
    evaluation
}

/// The distinct properties `selector` consults, in declaration order: what
/// a [`Conformance`] names. A related selector consults other objects and
/// a pattern names no one property, so neither adds any.
fn consulted_properties<'a>(selector: &'a Selector, found: &mut Vec<PropertyRef<'a>>) {
    let mut add = |set: Option<&'a str>, name: &'a str| {
        if !found
            .iter()
            .any(|seen| seen.set == set && seen.name == name)
        {
            found.push(PropertyRef { set, name });
        }
    };
    match selector {
        Selector::Property {
            property_set,
            property,
            ..
        } => add(property_set.as_deref(), property),
        Selector::AllOf { operands } | Selector::AnyOf { operands } => {
            for operand in operands {
                consulted_properties(operand, found);
            }
        }
        Selector::Not { operand } | Selector::Certain { operand } => {
            consulted_properties(operand, found);
        }
        Selector::Expression { expression } => {
            let mut pending: Vec<&'a Expression> = vec![expression];
            while let Some(node) = pending.pop() {
                if let Expression::Property {
                    property_set,
                    property,
                    ..
                } = node
                {
                    add(property_set.as_deref(), property);
                }
                // Operands in written order: the stack takes them reversed.
                pending.extend(node.children().into_iter().rev());
            }
        }
        Selector::All
        | Selector::PropertyPattern { .. }
        | Selector::EntityType { .. }
        | Selector::Classification { .. }
        | Selector::DerivedClass { .. }
        | Selector::Role { .. }
        | Selector::ObjectKind { .. }
        | Selector::DerivedGroup { .. }
        | Selector::Discipline { .. }
        | Selector::Source { .. }
        | Selector::RuleOutcome { .. }
        | Selector::Objects { .. }
        | Selector::Related { .. } => {}
    }
}
