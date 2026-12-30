//! Which members of a list decided an aggregate, for the explanation of an
//! expression rule's outcome: what was read of each, the comparison it
//! failed and where it lies.
//!
//! Nothing here is read or measured while objects pass: the members are
//! those the aggregate ranged over
//! ([`ObjectLeaves::keeping_members`]), and only the ones named are
//! evaluated again, in a budget of their own, so an explanation never
//! changes what a rule is refused.

use axioval_engine::expression::{
    Evaluation, Held, Interval, NotEvaluated, Value, budget, evaluate_compared,
};
use axioval_engine::{MeasuredMember, Measurement, MemberValue};
use axioval_ir::contract::{AggregateFunction, Expression};
use axioval_ir::{
    Comparison, DecidingMember, DecidingMembers, Explanation, Figure, MAX_DECIDING_MEMBERS,
    MemberPlace,
};

use crate::expression_leaves::{Kept, KeptMembers, ObjectLeaves, measured_words};
use crate::expression_requirement::failing;
use crate::places;

type Read = Result<Value, NotEvaluated>;

/// Names in `explanation`, at every aggregate on its deciding path, the
/// members that decided it.
pub(crate) fn name_members(
    (expression, root): (&Expression, &str),
    leaves: &mut ObjectLeaves<'_>,
    explanation: &mut Explanation,
) {
    let kept = leaves.kept.take().unwrap_or_default();
    if kept.is_empty() {
        return;
    }
    let mut aggregates = Vec::new();
    listed(expression, root.to_owned(), &mut aggregates);
    for (path, aggregate) in aggregates {
        let Expression::Aggregate {
            function,
            value: Some(value),
            ..
        } = aggregate
        else {
            continue;
        };
        let Some(entry) = explanation
            .entries
            .iter_mut()
            .find(|entry| entry.deciding && entry.path == path)
        else {
            continue;
        };
        let value_path = format!("{path}.aggregate.value");
        let Some(kept) = kept.iter().find(|kept| kept.path == value_path) else {
            continue;
        };
        let shown = entry.value.as_deref();
        let Some(chosen) = chosen(*function, shown, &kept.values) else {
            continue;
        };
        let of = kept.values.len();
        let (members, _) = budget::built(|| named(leaves, (*function, value), kept, &chosen));
        let told: usize = members.iter().map(|member| member.joined.max(1)).sum();
        let more = chosen.len() - told;
        entry.members = Some(Box::new(DecidingMembers { members, more, of }));
    }
}

/// Every aggregate of `expression` outside another member scope, by path.
fn listed<'e>(expression: &'e Expression, path: String, into: &mut Vec<(String, &'e Expression)>) {
    if matches!(expression, Expression::Aggregate { .. }) {
        into.push((path, expression));
        return;
    }
    let children = expression.children();
    let kind = expression.kind();
    let names: &[&str] = match expression {
        Expression::And { .. }
        | Expression::Or { .. }
        | Expression::Coalesce { .. }
        | Expression::Min { .. }
        | Expression::Max { .. } => {
            for (index, child) in children.into_iter().enumerate() {
                listed(child, format!("{path}.{kind}[{index}]"), into);
            }
            return;
        }
        Expression::Not { .. }
        | Expression::IsDefined { .. }
        | Expression::IsUndefined { .. }
        | Expression::Negate { .. }
        | Expression::Abs { .. }
        | Expression::Round { .. }
        | Expression::InUnit { .. } => &["operand"],
        Expression::Implies { .. } => &["antecedent", "consequent"],
        Expression::Xor { .. }
        | Expression::Compare { .. }
        | Expression::Add { .. }
        | Expression::Subtract { .. }
        | Expression::Multiply { .. }
        | Expression::Divide { .. } => &["left", "right"],
        Expression::Between { .. } => &["operand", "low", "high"],
        _ => return,
    };
    for (name, child) in names.iter().zip(children) {
        listed(child, format!("{path}.{kind}.{name}"), into);
    }
}

/// The members, by index, that made `function` over `values` come to what
/// it is `shown` as (`None` where it is not evaluated); `None` for a
/// function whose value every member makes alike.
fn chosen(
    function: AggregateFunction,
    shown: Option<&str>,
    values: &[(bool, Read)],
) -> Option<Vec<usize>> {
    use AggregateFunction as F;
    let having = |test: &dyn Fn(bool, &Read) -> bool| -> Vec<usize> {
        values
            .iter()
            .enumerate()
            .filter(|(_, (certain, value))| test(*certain, value))
            .map(|(index, _)| index)
            .collect()
    };
    let truth =
        |wanted: bool| having(&|certain, value| certain && *value == Ok(Value::Boolean(wanted)));
    let unknown = || having(&|_, value| matches!(value, Ok(Value::Null)));
    let undecided =
        || having(&|certain, value| !certain || matches!(value, Ok(Value::Null) | Err(_)));
    let quantified = matches!(function, F::Any | F::All | F::None);
    Some(match shown {
        _ if !quantified && !matches!(function, F::Min | F::Max) => return None,
        None => undecided(),
        Some("null") => unknown(),
        // `none` is true of members that are each false.
        Some(held) if quantified => truth((held == "true") != (function == F::None)),
        Some(_) => extreme(function == F::Min, values),
    })
}

/// The members that may hold the least (or greatest) value.
fn extreme(least: bool, values: &[(bool, Read)]) -> Vec<usize> {
    let numbers = || {
        values
            .iter()
            .enumerate()
            .filter_map(|(index, (certain, value))| match value {
                Ok(Value::Number { value, .. }) => {
                    // The greatest is the least of the negated values.
                    let (lower, upper) = if least {
                        (value.lower, value.upper)
                    } else {
                        (-value.upper, -value.lower)
                    };
                    Some((index, *certain, Interval { lower, upper }))
                }
                _ => None,
            })
    };
    let best = numbers()
        .filter(|(_, certain, _)| *certain)
        .map(|(.., value)| value.upper)
        .fold(f64::INFINITY, f64::min);
    numbers()
        .filter(|(.., value)| value.lower <= best)
        .map(|(index, ..)| index)
        .collect()
}

/// The members `chosen` as a finding names them, the most telling first:
/// those that have a length by it, the longest first, then the others in the
/// list's order. Stretches that go on in a straight line with the same
/// comparison are one.
fn named(
    leaves: &ObjectLeaves<'_>,
    asked: (AggregateFunction, &Expression),
    kept: &Kept<'_>,
    chosen: &[usize],
) -> Vec<DecidingMember> {
    let mut runs: Vec<(f64, Vec<usize>)> = Vec::new();
    let mut last: Option<Lying> = None;
    for &index in chosen {
        let lying = Lying::of(kept, index);
        let goes_on = matches!((&last, &lying), (Some(last), Some(next)) if last.leads_to(next));
        let long = lying.as_ref().map_or(0.0, |lying| lying.length);
        match runs.last_mut() {
            Some((length, run)) if goes_on => {
                *length += long;
                run.push(index);
            }
            _ => runs.push((long, vec![index])),
        }
        last = lying;
    }
    // Stable, so equal ones stay in the list's order.
    runs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut members: Vec<DecidingMember> = Vec::new();
    // What a run falls into is no longer than the run, so the longest are
    // among those of the first runs.
    for (_, run) in runs.into_iter().take(MAX_DECIDING_MEMBERS) {
        let mut open: Option<DecidingMember> = None;
        for index in run {
            let next = member(leaves, asked, kept, index);
            open = Some(match open.take() {
                Some(before) if alike(&before, &next) => joined(before, next),
                Some(before) => {
                    members.push(before);
                    next
                }
                None => next,
            });
        }
        members.extend(open);
    }
    let long = |member: &DecidingMember| member.length.map_or(0.0, Figure::get);
    members.sort_by(|a, b| long(b).total_cmp(&long(a)).then(a.index.cmp(&b.index)));
    members.truncate(MAX_DECIDING_MEMBERS);
    members
}

/// A member that is a stretch of a line.
struct Lying {
    index: usize,
    place: MemberPlace,
    length: f64,
}

impl Lying {
    fn of(kept: &Kept<'_>, index: usize) -> Option<Self> {
        let KeptMembers::Measured(members) = &kept.members else {
            return None;
        };
        let member = members.get(index)?;
        let place = place(member)?;
        place.end?;
        Some(Self {
            index,
            place,
            length: figure(member, "length")?.get(),
        })
    }

    /// Whether `next` follows it in the list and goes on from its end in a
    /// straight line.
    fn leads_to(&self, next: &Self) -> bool {
        self.index + 1 == next.index && self.place.leads_to(&next.place)
    }
}

/// Whether two stretches came to the same for the same reason.
fn alike(one: &DecidingMember, other: &DecidingMember) -> bool {
    one.uncertain == other.uncertain
        && one.value == other.value
        && one.not_evaluated == other.not_evaluated
        && one.comparison == other.comparison
}

/// Two stretches as one, from where the first starts to where the second ends.
fn joined(mut one: DecidingMember, other: DecidingMember) -> DecidingMember {
    if let (Some(place), Some(end)) = (&mut one.place, &other.place) {
        place.end = end.end;
    }
    one.length = one
        .length
        .zip(other.length)
        .and_then(|(a, b)| Figure::new(a.get() + b.get()));
    one.joined = one.joined.max(1) + 1;
    // A key names one member.
    one.key = None;
    one.objects.extend(other.objects);
    one.objects.sort();
    one.objects.dedup();
    one
}

fn member(
    leaves: &ObjectLeaves<'_>,
    (function, value): (AggregateFunction, &Expression),
    kept: &Kept<'_>,
    index: usize,
) -> DecidingMember {
    let (certain, read) = &kept.values[index];
    let none = function == AggregateFunction::None;
    let explained = |leaves: &mut ObjectLeaves<'_>| {
        let evaluation = evaluate_compared(value, &kept.path, leaves);
        comparison(value, &kept.path, &evaluation, none)
    };
    let (shown, not_evaluated) = match read {
        Ok(value) => (Some(value.to_string()), None),
        Err(why) => (None, Some(why.reason.to_string())),
    };
    let mut told = DecidingMember {
        index: index + 1,
        joined: 0,
        name: String::new(),
        uncertain: !certain,
        value: shown,
        not_evaluated,
        comparison: None,
        key: None,
        place: None,
        length: None,
        objects: Vec::new(),
    };
    match &kept.members {
        KeptMembers::Objects(objects) => {
            let object = objects[index];
            told.name = object.id.to_string();
            told.objects = vec![object.id.clone()];
            told.comparison = explained(&mut leaves.member(object));
        }
        KeptMembers::Measured(members) => {
            let member = &members[index];
            (told.name, told.objects) = measured_words(member, index, kept.values.len());
            told.comparison = explained(&mut leaves.measured_member(member));
            told.key = match member.fields.get(places::KEY) {
                Some(MemberValue::Text { text }) => Some(text.clone()),
                _ => None,
            };
            told.length = figure(member, "length");
            told.place = place(member);
        }
    }
    told.objects.sort();
    told.objects.dedup();
    told
}

/// The comparison that decided a member's `value`: the one it failed, or,
/// where no member may be so (`none`), the contrary of the one it met.
fn comparison(
    value: &Expression,
    root: &str,
    evaluation: &Evaluation,
    none: bool,
) -> Option<Comparison> {
    if none {
        let held = match &evaluation.outcome {
            Ok(Value::Boolean(false)) => return None,
            Ok(Value::Boolean(true)) => Some(true),
            _ => None,
        };
        return alone(evaluation, root, held)?.contrary();
    }
    decided(value, root, evaluation)
}

/// The comparison that made `expression` false, or left it undecided: the
/// one a finding names, else the only one that can have.
pub(crate) fn decided(
    expression: &Expression,
    root: &str,
    evaluation: &Evaluation,
) -> Option<Comparison> {
    match &evaluation.outcome {
        Ok(Value::Boolean(false)) => {
            let (path, _) = failing(expression, root, evaluation);
            let named = evaluation.compared.iter().find(|held| held.path == path);
            if let Some(named) = named {
                return Some(named.comparison.clone());
            }
            alone(evaluation, &path, Some(false))
        }
        Err(_) => alone(evaluation, root, None),
        Ok(_) => None,
    }
}

/// The comparison that made `expression` what it is, true included.
pub(crate) fn judged(
    expression: &Expression,
    root: &str,
    evaluation: &Evaluation,
) -> Option<Comparison> {
    match &evaluation.outcome {
        Ok(Value::Boolean(true)) => alone(evaluation, root, Some(true)),
        _ => decided(expression, root, evaluation),
    }
}

/// The one comparison that came to `held` among those whose truth is that of
/// `root`, but for what stands beside them in an `and` or an `or`, or where a
/// condition chose it; `None` where several did.
fn alone(evaluation: &Evaluation, root: &str, held: Option<bool>) -> Option<Comparison> {
    let decides = |path: &str| {
        path.strip_prefix(root).is_some_and(|rest| {
            rest.split('.').skip(1).all(|step| {
                ["and[", "or[", "branches["]
                    .iter()
                    .any(|list| step.starts_with(list))
                    || ["if", "then", "else"].contains(&step)
            })
        })
    };
    let mut found = evaluation
        .compared
        .iter()
        .filter(|made: &&Held| made.held == held && decides(&made.path));
    let one = found.next()?;
    found.next().is_none().then(|| one.comparison.clone())
}

/// The middle of what is known of a member's field.
fn figure(member: &MeasuredMember, field: &str) -> Option<Figure> {
    let MemberValue::Measured(measured) = member.fields.get(field)? else {
        return None;
    };
    let (Measurement::Value { lower, upper, .. }
    | Measurement::Rounded { lower, upper, .. }
    | Measurement::Cited { lower, upper, .. }) = measured.parts().0
    else {
        return None;
    };
    Figure::new(lower.midpoint(*upper))
}

fn place(member: &MeasuredMember) -> Option<MemberPlace> {
    let point = |fields: [&str; 3]| {
        let [x, y, z] = fields.map(|field| figure(member, field));
        Some([x?, y?, z?])
    };
    match (point(places::START), point(places::END)) {
        (Some(start), Some(end)) => Some(MemberPlace {
            start,
            end: Some(end),
        }),
        _ => point(places::POINT).map(|start| MemberPlace { start, end: None }),
    }
}
