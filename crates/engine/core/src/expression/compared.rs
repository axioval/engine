//! A comparison an expression makes, as data for the finding it decides.

use axioval_ir::contract::{Expression, ExpressionComparison};
use axioval_ir::{Amount, Compared, Comparison, Limit};

use super::evaluate::Value;

/// A number, a point or an interval, as data; `None` for any other value.
#[must_use]
pub fn amount(value: &Value) -> Option<Amount> {
    let Value::Number { value, unit } = value else {
        return None;
    };
    let named = (!unit.is_plain()).then(|| unit.to_string().into());
    Amount::new(value.lower, value.upper, named)
}

/// What `expression` reads, where it reads one thing.
#[must_use]
pub fn read(expression: &Expression) -> Compared {
    match expression {
        Expression::InUnit { operand, .. } => read(operand),
        // A value and what stands for it where the source states none.
        Expression::Coalesce { operands, .. }
            if operands
                .split_first()
                .is_some_and(|(_, rest)| rest.iter().all(stated)) =>
        {
            read(&operands[0])
        }
        Expression::Property {
            property_set,
            property,
            ..
        } => match property_set.as_deref() {
            Some(axioval_ir::MEASURED_SET) => Compared::Measured {
                name: property.as_str().into(),
            },
            Some(axioval_ir::MEMBER_SET) => Compared::Field {
                list: None,
                field: property.as_str().into(),
            },
            Some(axioval_ir::VALUE_SET) => Compared::Derived {
                name: property.as_str().into(),
            },
            _ => Compared::Property {
                property_set: property_set.as_deref().map(Into::into),
                property: property.as_str().into(),
            },
        },
        Expression::Parameter { name, .. } => Compared::Parameter {
            name: name.as_str().into(),
        },
        Expression::Derived { name, .. } => Compared::Derived {
            name: name.as_str().into(),
        },
        Expression::Aggregate { function, .. } => {
            if *function == axioval_ir::contract::AggregateFunction::Count {
                Compared::Count
            } else {
                Compared::Aggregate {
                    function: *function,
                }
            }
        }
        _ => Compared::Computed,
    }
}

/// Whether `expression` states a bound rather than a value of the model: a
/// constant, a parameter of the rule, or either in a unit or negated.
fn stated(expression: &Expression) -> bool {
    match expression {
        Expression::Literal { .. } | Expression::Parameter { .. } => true,
        Expression::InUnit { operand, .. } | Expression::Negate { operand, .. } => stated(operand),
        _ => false,
    }
}

fn limit((expression, value): (&Expression, &Value), exclusive: bool) -> Option<Limit> {
    Some(Limit {
        amount: amount(value)?,
        exclusive,
        parameter: match read(expression) {
            Compared::Parameter { name } => Some(name),
            _ => None,
        },
    })
}

/// `left operator right` over two numbers: the side that states a bound is
/// the limit, the right one where neither or both do. `None` where they are
/// no numbers, or the operator asks for no bound.
pub(super) fn compare(
    operator: ExpressionComparison,
    left: (&Expression, &Value),
    right: (&Expression, &Value),
) -> Option<Comparison> {
    use ExpressionComparison as C;
    let turned = stated(left.0) && !stated(right.0);
    let (value, bound) = if turned { (right, left) } else { (left, right) };
    let least = |exclusive| Some((Some(exclusive), None));
    let most = |exclusive| Some((None, Some(exclusive)));
    let (least, most) = match (operator, turned) {
        (C::Equals, _) => Some((Some(false), Some(false))),
        (C::GreaterThanOrEquals, false) | (C::LessThanOrEquals, true) => least(false),
        (C::GreaterThan, false) | (C::LessThan, true) => least(true),
        (C::LessThanOrEquals, false) | (C::GreaterThanOrEquals, true) => most(false),
        (C::LessThan, false) | (C::GreaterThan, true) => most(true),
        _ => None,
    }?;
    let of = |exclusive: Option<bool>| match exclusive {
        Some(exclusive) => limit(bound, exclusive).map(|limit| Some(std::sync::Arc::new(limit))),
        None => Some(None),
    };
    Some(Comparison {
        compared: std::sync::Arc::new(read(value.0)),
        value: amount(value.1)?,
        at_least: of(least)?,
        at_most: of(most)?,
    })
}

/// `operand` between `low` and `high`, each with whether the bound itself
/// is within.
pub(super) fn between(
    operand: (&Expression, &Value),
    (low, low_inclusive): ((&Expression, &Value), bool),
    (high, high_inclusive): ((&Expression, &Value), bool),
) -> Option<Comparison> {
    Some(Comparison {
        compared: std::sync::Arc::new(read(operand.0)),
        value: amount(operand.1)?,
        at_least: Some(std::sync::Arc::new(limit(low, !low_inclusive)?)),
        at_most: Some(std::sync::Arc::new(limit(high, !high_inclusive)?)),
    })
}
