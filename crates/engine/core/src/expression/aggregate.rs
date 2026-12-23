//! The value of an aggregate over its members.
//!
//! A member whose membership cannot be decided is never dropped: `count`,
//! `sum`, `min`, `max` and `distinctCount` widen to every result it allows,
//! `any`, `all` and `none` follow Kleene logic over membership and truth,
//! and `average` is not evaluated.
//!
//! A member value that is `null` is never skipped and never false: it
//! makes `sum`, `min`, `max`, `average` and `distinctCount` `null`, and it
//! is an unknown truth for `any`, `all` and `none`, as `or` and `and` read
//! `null`. Members that state nothing are left out by the author, with a
//! `where` or a `coalesce` in the `value`.

use std::collections::BTreeSet;

use axioval_ir::contract::AggregateFunction;

use super::evaluate::{Member, NotEvaluated, Reason, Value, carried, off};
use super::interval::Interval;
use super::unit::Unit;

/// Why an aggregate has no value: a member's own value is not evaluated,
/// or the aggregate itself cannot be decided.
pub(super) enum Failure {
    Member(NotEvaluated),
    Here(Reason),
}

fn undecided(members: &[Member]) -> Failure {
    Failure::Here(Reason::UndecidedMembers(
        members.iter().filter(|member| !member.certain).count(),
    ))
}

/// The truths a member's value may be: whether it can be true, false and
/// `null` (unknown). A value not evaluated may be any.
#[derive(Clone, Copy)]
struct Can {
    true_: bool,
    false_: bool,
    null: bool,
}

/// A member's possible truths.
fn truth(member: &Member) -> Result<Can, Failure> {
    let can = |true_, false_, null| Can {
        true_,
        false_,
        null,
    };
    match &member.value {
        Ok(Value::Boolean(value)) => Ok(can(*value, !*value, false)),
        Ok(Value::Null) => Ok(can(false, false, true)),
        Ok(other) => Err(Failure::Here(Reason::Mismatch(message!(
            "a member's value is {kind}, not a truth",
            kind = other.kind()
        )))),
        Err(_) => Ok(can(true, true, true)),
    }
}

/// `any` (or `all`) over every way the undecided members may belong and
/// every truth a member not evaluated may have: true, false or `null` when
/// every way agrees, otherwise not evaluated, naming a member's own reason
/// where there is one.
///
/// `all` holds for a set of at least one member, each true, and fails for
/// an empty set or one with a false member; `any` holds for a set with a
/// true member and fails for one whose members are all false. Otherwise a
/// `null` member leaves either `null`, as Kleene's `and` and `or`.
fn quantified(all: bool, members: &[Member]) -> Result<Value, Failure> {
    let mut certain = Vec::new();
    let mut possible = Vec::new();
    let mut cause = None;
    for member in members {
        let can = truth(member)?;
        if let Err(why) = &member.value {
            cause.get_or_insert_with(|| why.clone());
        }
        if member.certain {
            certain.push(can);
        } else {
            possible.push(can);
        }
    }
    let every = |test: fn(&Can) -> bool| certain.iter().all(test);
    let some = |test: fn(&Can) -> bool| certain.iter().chain(&possible).any(test);
    let (may_hold, may_fail, may_be_null) = if all {
        (
            // Every included member true, and at least one included.
            every(|can| can.true_) && (!certain.is_empty() || some(|can| can.true_)),
            // An included member false, or none included.
            certain.is_empty() || some(|can| can.false_),
            // No included member false, and one unknown.
            every(|can| can.true_ || can.null) && some(|can| can.null),
        )
    } else {
        (
            some(|can| can.true_),
            every(|can| can.false_),
            every(|can| can.false_ || can.null) && some(|can| can.null),
        )
    };
    match (may_hold, may_fail, may_be_null) {
        (true, false, false) => Ok(Value::Boolean(true)),
        (false, true, false) => Ok(Value::Boolean(false)),
        (false, false, true) => Ok(Value::Null),
        _ => Err(cause.map_or_else(|| undecided(members), Failure::Member)),
    }
}

/// The aggregate `function` over `members`; `typed` is the unit the
/// members' value is typed in, if the expression tells, which a sum over no
/// member takes.
pub(super) fn aggregate(
    function: AggregateFunction,
    members: &[Member],
    typed: &dyn Fn() -> Option<Unit>,
) -> Result<Value, Failure> {
    use AggregateFunction as F;
    match function {
        F::Count => {
            let certain = members.iter().filter(|member| member.certain).count();
            Ok(count(certain, members.len()))
        }
        F::Any => quantified(false, members),
        F::None => match quantified(false, members)? {
            Value::Boolean(any) => Ok(Value::Boolean(!any)),
            other => Ok(other),
        },
        F::All => quantified(true, members),
        F::Sum | F::Min | F::Max | F::Average => numeric(function, members, typed),
        F::DistinctCount => distinct(members),
    }
}

/// A count between `lower` and `upper`, exact when they agree.
#[allow(clippy::cast_precision_loss)]
fn count(lower: usize, upper: usize) -> Value {
    Value::Number {
        value: Interval {
            lower: lower as f64,
            upper: upper as f64,
        },
        unit: Unit::NONE,
    }
}

/// The members' numeric values: certain ones, then those of undecided
/// members, and their one unit.
type Numbers = (Vec<Interval>, Vec<Interval>, Option<Unit>);

/// Whether a member's `null` value makes the aggregate `null`: `Some(true)`
/// when a certain member states none, `Some(false)` when only undecided
/// ones do (the result depends on whether they belong), `None` when every
/// member states a value.
fn stated_absent(members: &[Member]) -> Option<bool> {
    let mut null = members
        .iter()
        .filter(|member| member.value == Ok(Value::Null));
    let first = null.next()?;
    Some(first.certain || null.any(|member| member.certain))
}

/// How far the rounding of the members' measured values may move what
/// `function` makes of them: the sum by all of theirs together, the mean by
/// their share, the least or greatest by the most of any. `None` where none
/// states its own and the result, one of the values, keeps what its
/// dimension allows.
fn rounding(function: AggregateFunction, members: &[Member]) -> Option<f64> {
    use AggregateFunction as F;
    let values = || {
        members.iter().filter_map(|member| match &member.value {
            Ok(Value::Number { value, unit }) => Some((*value, unit)),
            _ => None,
        })
    };
    let offs = || values().map(|(value, unit)| off(value, unit));
    match function {
        F::Sum => Some(offs().sum()),
        #[allow(clippy::cast_precision_loss)]
        F::Average => Some(offs().sum::<f64>() / values().count().max(1) as f64),
        _ => values()
            .any(|(_, unit)| unit.stated_rounding().is_some())
            .then(|| offs().fold(0.0, f64::max)),
    }
}

fn numbers(members: &[Member]) -> Result<Numbers, Failure> {
    let (mut certain, mut possible, mut unit): Numbers = (Vec::new(), Vec::new(), None);
    for member in members {
        let value = match &member.value {
            Err(why) => return Err(Failure::Member(why.clone())),
            Ok(Value::Null) => continue,
            Ok(Value::Number { value, unit: own }) => {
                unit = Some(match &unit {
                    Some(unit) if unit != own => {
                        return Err(Failure::Here(Reason::Mismatch(message!(
                            "the members' values are in {unit} and {own}, which differ",
                            unit,
                            own
                        ))));
                    }
                    Some(unit) => unit
                        .compared(own)
                        .map_err(|why| Failure::Here(Reason::Mismatch(why)))?,
                    None => own.clone(),
                });
                *value
            }
            Ok(other) => {
                return Err(Failure::Here(Reason::Mismatch(message!(
                    "a member's value is {kind}, not a number",
                    kind = other.kind()
                ))));
            }
        };
        if member.certain {
            certain.push(value);
        } else {
            possible.push(value);
        }
    }
    Ok((certain, possible, unit))
}

fn numeric(
    function: AggregateFunction,
    members: &[Member],
    typed: &dyn Fn() -> Option<Unit>,
) -> Result<Value, Failure> {
    use AggregateFunction as F;
    // A certain member stating no value decides, whatever the others are.
    if stated_absent(members) == Some(true) {
        return Ok(Value::Null);
    }
    let (certain, possible, unit) = numbers(members)?;
    if stated_absent(members).is_some() {
        return Err(undecided(members));
    }
    let Some(unit) = unit else {
        // No member has a value, or none is surely there.
        return if members.iter().any(|member| !member.certain) && function != F::Sum {
            Err(undecided(members))
        } else if function == F::Sum {
            // Zero of the members' typed unit, so it compares with a bound
            // in that unit; a plain zero where only a read could tell.
            let unit = typed().unwrap_or(Unit::NONE);
            unit.scaled()
                .map_err(|why| Failure::Here(Reason::Mismatch(why)))?;
            Ok(Value::Number {
                value: Interval::point(0.0),
                unit,
            })
        } else {
            Ok(Value::Null)
        };
    };
    let refused = |why| Failure::Here(Reason::Mismatch(why));
    match function {
        F::Sum => unit.scaled().map_err(refused)?,
        F::Average => unit.logarithmic().map_err(refused)?,
        _ => {}
    }
    let overflow = |_| Failure::Here(Reason::Overflow);
    let value = match function {
        F::Sum => {
            let mut total = Interval::point(0.0);
            for value in &certain {
                total = total.plus(*value).map_err(overflow)?;
            }
            // An undecided member adds its value or nothing.
            for value in &possible {
                total = total
                    .plus(value.hull(Interval::point(0.0)))
                    .map_err(overflow)?;
            }
            total
        }
        F::Min | F::Max => {
            let least = function == F::Min;
            let pick = |left: Interval, right: Interval| {
                if least {
                    left.min(right)
                } else {
                    left.max(right)
                }
            };
            let Some(sure) = certain.iter().copied().reduce(pick) else {
                // Every value belongs to an undecided member: there may be none.
                return Err(undecided(members));
            };
            // An undecided member may lower a minimum (raise a maximum), and
            // otherwise leaves the certain ones' value.
            possible
                .iter()
                .fold(sure, |result, value| result.hull(pick(result, *value)))
        }
        _ => {
            if !possible.is_empty() {
                return Err(undecided(members));
            }
            let mut total = Interval::point(0.0);
            for value in &certain {
                total = total.plus(*value).map_err(overflow)?;
            }
            #[allow(clippy::cast_precision_loss)]
            let count = Interval::point(certain.len() as f64);
            total
                .divided_by(count)
                .map_err(|_| Failure::Here(Reason::Overflow))?
        }
    };
    let unit = match rounding(function, members) {
        Some(rounding) => carried(unit, rounding),
        None => unit,
    };
    Ok(Value::Number { value, unit })
}

/// A value's identity for counting distinct values: its text, or its
/// exact number with unit.
fn key(value: &Value) -> Result<Option<String>, Failure> {
    Ok(Some(match value {
        Value::Null => return Ok(None),
        Value::Number { value, unit } if value.is_point() => {
            axioval_ir::wording::quantity(value.lower, unit)
        }
        Value::Number { .. } => {
            return Err(Failure::Here(Reason::Mismatch(
                "a member's value is an interval, which no distinct count can tell apart".into(),
            )));
        }
        other => other.to_string(),
    }))
}

fn distinct(members: &[Member]) -> Result<Value, Failure> {
    if stated_absent(members) == Some(true) {
        return Ok(Value::Null);
    }
    if let Some(why) = members
        .iter()
        .find_map(|member| member.value.as_ref().err())
    {
        return Err(Failure::Member(why.clone()));
    }
    if stated_absent(members).is_some() {
        return Err(undecided(members));
    }
    let mut certain = BTreeSet::new();
    let mut possible = BTreeSet::new();
    for member in members {
        let value = member
            .value
            .as_ref()
            .map_err(|why| Failure::Member(why.clone()))?;
        if let Some(key) = key(value)? {
            if member.certain {
                certain.insert(key);
            } else {
                possible.insert(key);
            }
        }
    }
    let upper = certain.union(&possible).count();
    Ok(count(certain.len(), upper))
}
