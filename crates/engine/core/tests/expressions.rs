//! The expression evaluator and type checker.
#![allow(missing_docs, clippy::float_cmp)]
use std::collections::BTreeMap;

use axioval_engine::expression::{
    ExpressionContext, Interval, Leaf, Reason, Type, TypeEnvironment, TypeErrorKind, Unit, Value,
    check, check_as, evaluate,
};
use axioval_ir::QuantityDimension;
use axioval_ir::contract::Expression;
use serde_json::json;

fn expression(value: serde_json::Value) -> Expression {
    let expression: Expression = serde_json::from_value(value).unwrap();
    expression.validate().unwrap();
    expression
}

/// Parameters by name: a value, or unreadable when absent.
#[derive(Default)]
struct Context {
    parameters: BTreeMap<String, Value>,
    properties: BTreeMap<String, Value>,
}

impl ExpressionContext for Context {
    fn property(&mut self, _: Option<&str>, name: &str) -> Leaf {
        self.properties.get(name).cloned().map_or_else(
            || Leaf::unreadable(format!("`{name}` is not measured")),
            Leaf::stated,
        )
    }

    fn parameter(&mut self, name: &str) -> Leaf {
        self.parameters.get(name).cloned().map_or_else(
            || Leaf::unreadable(format!("`{name}` is unknown")),
            Leaf::stated,
        )
    }
}

fn parameter(name: &str) -> serde_json::Value {
    json!({"kind": "parameter", "name": name})
}

/// `SplitMix64`: a small seeded generator, so every run tests the same cases.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn one_of(&mut self, values: [f64; 3]) -> f64 {
        match self.below(3) {
            0 => values[0],
            1 => values[1],
            _ => values[2],
        }
    }
}

/// A random arithmetic tree over the parameters `a`, `b`, `c`.
fn tree(random: &mut Random, depth: u32) -> serde_json::Value {
    if depth == 0 || random.below(4) == 0 {
        return match random.below(4) {
            0 => {
                json!({"kind": "literal", "value": {"type": "number", "value": random.unit() * 10.0 - 5.0}})
            }
            1 => parameter("a"),
            2 => parameter("b"),
            _ => parameter("c"),
        };
    }
    let mut next = || tree(random, depth - 1);
    let (left, right) = (next(), next());
    match random.below(11) {
        0 => json!({"kind": "add", "left": left, "right": right}),
        1 => json!({"kind": "subtract", "left": left, "right": right}),
        2 => json!({"kind": "multiply", "left": left, "right": right}),
        3 => json!({"kind": "divide", "left": left, "right": right}),
        4 => json!({"kind": "min", "operands": [left, right]}),
        5 => json!({"kind": "max", "operands": [left, right]}),
        6 => json!({"kind": "negate", "operand": left}),
        7 => json!({"kind": "abs", "operand": left}),
        8 => json!({"kind": "sqrt", "operand": {"kind": "abs", "operand": left}}),
        9 => json!({"kind": "sin", "operand": {"kind": "multiply", "left": left,
            "right": {"kind": "literal", "value": {"type": "quantity", "value": 1.0, "unit": "rad"}}}}),
        _ => json!({"kind": "convertSlope", "operand": left, "from": "ratio", "to": "percent"}),
    }
}

/// The same tree over points, in plain floating point.
fn reference(expression: &Expression, points: &BTreeMap<&str, f64>) -> Option<f64> {
    use axioval_ir::contract::ScalarValue;
    let value = |operand: &Expression| reference(operand, points);
    Some(match expression {
        Expression::Literal {
            value: ScalarValue::Number { value } | ScalarValue::Quantity { value, .. },
            ..
        } => *value,
        Expression::Parameter { name, .. } => points[name.as_str()],
        Expression::Add { left, right, .. } => value(left)? + value(right)?,
        Expression::Subtract { left, right, .. } => value(left)? - value(right)?,
        Expression::Multiply { left, right, .. } => value(left)? * value(right)?,
        Expression::Divide { left, right, .. } => value(left)? / value(right)?,
        Expression::Min { operands, .. } => value(&operands[0])?.min(value(&operands[1])?),
        Expression::Max { operands, .. } => value(&operands[0])?.max(value(&operands[1])?),
        Expression::Negate { operand, .. } => -value(operand)?,
        Expression::Abs { operand, .. } => value(operand)?.abs(),
        Expression::Sqrt { operand, .. } => value(operand)?.sqrt(),
        Expression::Sin { operand, .. } => value(operand)?.sin(),
        Expression::ConvertSlope { operand, .. } => value(operand)? * 100.0,
        _ => return None,
    })
}

#[test]
fn intervals_hold_the_value_of_every_point_they_allow() {
    let mut random = Random(0x5EED);
    let mut checked = 0;
    for _ in 0..4000 {
        let expression = expression(tree(&mut random, 5));
        let mut context = Context::default();
        let mut points = BTreeMap::new();
        for name in ["a", "b", "c"] {
            let lower = random.unit() * 20.0 - 10.0;
            let width = if random.below(2) == 0 {
                0.0
            } else {
                random.unit()
            };
            let point = lower + width * random.unit();
            points.insert(name, point);
            context.parameters.insert(
                name.into(),
                Value::Number {
                    value: Interval::new(lower, lower + width).unwrap(),
                    unit: Unit::NONE,
                },
            );
        }
        let Ok(Value::Number { value, .. }) = evaluate(&expression, "value", &mut context).outcome
        else {
            // Division by an interval around zero, or similar: not evaluated.
            continue;
        };
        let exact = reference(&expression, &points).unwrap();
        assert!(
            value.contains(exact),
            "{exact} is outside {value:?} for {}",
            serde_json::to_string(&expression).unwrap()
        );
        checked += 1;
    }
    assert!(checked > 2000, "only {checked} trees were evaluated");
}

/// A truth leaf: true, false, `null`, or not evaluated.
fn truth(state: &str) -> serde_json::Value {
    match state {
        "T" => json!({"kind": "literal", "value": {"type": "boolean", "value": true}}),
        "F" => json!({"kind": "literal", "value": {"type": "boolean", "value": false}}),
        "N" => json!({"kind": "null"}),
        _ => parameter("unknown"),
    }
}

fn kleene(value: serde_json::Value) -> &'static str {
    match evaluate(&expression(value), "r", &mut Context::default()).outcome {
        Ok(Value::Boolean(true)) => "T",
        Ok(Value::Boolean(false)) => "F",
        Ok(Value::Null) => "N",
        Ok(other) => panic!("{other:?}"),
        Err(_) => "U",
    }
}

/// The four states of a truth's place: true, false, `null` (a value stated
/// absent) and not evaluated (`U`).
const STATES: [&str; 4] = ["T", "F", "N", "U"];

#[test]
fn logic_follows_kleene_truth_tables_with_null_apart_from_not_evaluated() {
    // Rows: left T F N U; columns: right T F N U. `null` is Kleene's
    // unknown; not evaluated outranks it, as it may be any of the three.
    let tables = [
        ("and", ["TFNU", "FFFF", "NFNU", "UFUU"]),
        ("or", ["TTTT", "TFNU", "TNNU", "TUUU"]),
        ("implies", ["TFNU", "TTTT", "TNNU", "TUUU"]),
        ("xor", ["FTNU", "TFNU", "NNNU", "UUUU"]),
    ];
    for (kind, rows) in tables {
        for (left, row) in STATES.iter().zip(rows) {
            for (right, expected) in STATES.iter().zip(row.chars()) {
                let value = match kind {
                    "implies" => {
                        json!({"kind": kind, "antecedent": truth(left), "consequent": truth(right)})
                    }
                    "xor" => json!({"kind": kind, "left": truth(left), "right": truth(right)}),
                    _ => json!({"kind": kind, "operands": [truth(left), truth(right)]}),
                };
                assert_eq!(kleene(value), expected.to_string(), "{left} {kind} {right}");
            }
        }
    }
    let unary = [
        ("not", "FTNU"),
        ("isDefined", "TTFU"),
        ("isUndefined", "FFTU"),
    ];
    for (kind, row) in unary {
        for (operand, expected) in STATES.iter().zip(row.chars()) {
            assert_eq!(
                kleene(json!({"kind": kind, "operand": truth(operand)})),
                expected.to_string(),
                "{kind} {operand}"
            );
        }
    }
    // `not(x == 5)` on a stated absence is `null`, never true.
    let five = json!({"kind": "literal", "value": {"type": "integer", "value": 5}});
    assert_eq!(
        kleene(json!({"kind": "not", "operand":
            {"kind": "compare", "operator": "equals", "left": {"kind": "null"}, "right": five}})),
        "N"
    );
}

/// A number leaf: 3, `null`, or not evaluated.
fn number_state(state: &str) -> serde_json::Value {
    match state {
        "3" => json!({"kind": "literal", "value": {"type": "integer", "value": 3}}),
        "4" => json!({"kind": "literal", "value": {"type": "integer", "value": 4}}),
        "N" => json!({"kind": "null"}),
        _ => parameter("unknown"),
    }
}

#[test]
fn comparisons_and_set_tests_are_null_on_a_stated_absence() {
    let operands = ["3", "N", "U"];
    // Rows: left 3 N U; columns: right 3 N U.
    let tables = [
        ("equals", ["TNU", "NNU", "UUU"]),
        ("notEquals", ["FNU", "NNU", "UUU"]),
        ("lessThan", ["FNU", "NNU", "UUU"]),
        ("greaterThanOrEquals", ["TNU", "NNU", "UUU"]),
    ];
    for (operator, rows) in tables {
        for (left, row) in operands.iter().zip(rows) {
            for (right, expected) in operands.iter().zip(row.chars()) {
                let value = json!({"kind": "compare", "operator": operator,
                    "left": number_state(left), "right": number_state(right)});
                assert_eq!(
                    kleene(value),
                    expected.to_string(),
                    "{left} {operator} {right}"
                );
            }
        }
    }
    // `between(x, low, high)`: `null` anywhere is `null` unless the other
    // bound already fails.
    let between = |operand: &str, low: &str, high: &str| {
        kleene(json!({"kind": "between", "operand": number_state(operand),
            "low": number_state(low), "high": number_state(high)}))
    };
    assert_eq!(between("3", "3", "4"), "T");
    assert_eq!(between("N", "3", "4"), "N");
    assert_eq!(between("3", "N", "4"), "N");
    assert_eq!(between("4", "N", "3"), "F");
    assert_eq!(between("U", "3", "4"), "U");
    assert_eq!(between("N", "U", "4"), "U");
    // `oneOf` is `or` over equalities and `noneOf` its negation, so they
    // agree with `not oneOf` in every state.
    let cases = [
        ("3", vec!["3"], "T"),
        ("4", vec!["3"], "F"),
        ("N", vec!["3"], "N"),
        ("U", vec!["3"], "U"),
        ("3", vec!["N", "3"], "T"),
        ("4", vec!["N", "3"], "N"),
        ("4", vec!["U", "3"], "U"),
    ];
    for (operand, values, one_of) in cases {
        let values: Vec<_> = values.iter().map(|value| number_state(value)).collect();
        let set = |kind: &str| {
            kleene(json!({"kind": kind, "operand": number_state(operand), "values": values}))
        };
        let negated = kleene(json!({"kind": "not", "operand":
            {"kind": "oneOf", "operand": number_state(operand), "values": values}}));
        assert_eq!(set("oneOf"), one_of, "{operand} oneOf {values:?}");
        assert_eq!(set("noneOf"), negated, "{operand} noneOf {values:?}");
    }
}

#[test]
fn if_and_coalesce_over_every_state() {
    let three = json!({"kind": "literal", "value": {"type": "integer", "value": 3}});
    let four = json!({"kind": "literal", "value": {"type": "integer", "value": 4}});
    let run = |value: serde_json::Value| {
        evaluate(&expression(value), "r", &mut Context::default()).outcome
    };
    let choose = |condition: &str, then: &serde_json::Value| {
        run(
            json!({"kind": "if", "branches": [{"when": truth(condition), "then": then}],
            "else": three}),
        )
    };
    assert_eq!(choose("T", &four), Ok(Value::integer(4)));
    assert_eq!(choose("F", &four), Ok(Value::integer(3)));
    assert_eq!(choose("N", &four), Ok(Value::Null));
    assert!(matches!(
        choose("U", &four).map_err(|why| why.reason),
        Err(Reason::UndecidedCondition(_))
    ));
    // Branches that agree decide whatever the condition.
    assert_eq!(choose("N", &three), Ok(Value::integer(3)));
    assert_eq!(choose("U", &three), Ok(Value::integer(3)));
    // `coalesce` skips `null` and stops at the first value or the first
    // operand not evaluated.
    for (first, expected) in [
        ("T", Ok(Value::Boolean(true))),
        ("F", Ok(Value::Boolean(false))),
        ("N", Ok(Value::integer(3))),
    ] {
        assert_eq!(
            run(json!({"kind": "coalesce", "operands": [truth(first), three]})),
            expected
        );
    }
    assert!(run(json!({"kind": "coalesce", "operands": [truth("U"), three]})).is_err());
    assert_eq!(
        run(json!({"kind": "coalesce", "operands": [{"kind": "null"}, {"kind": "null"}]})),
        Ok(Value::Null)
    );
}

#[test]
fn null_is_a_stated_absence_and_never_not_evaluated() {
    let three = json!({"kind": "literal", "value": {"type": "integer", "value": 3}});
    let absent = json!({"kind": "null"});
    let unknown = parameter("unknown");
    let run = |value: serde_json::Value| {
        evaluate(&expression(value), "r", &mut Context::default()).outcome
    };
    assert!(run(json!({"kind": "isDefined", "operand": unknown})).is_err());
    assert_eq!(
        run(json!({"kind": "add", "left": absent, "right": three})),
        Ok(Value::Null)
    );
    assert_eq!(
        run(json!({"kind": "add", "left": unknown, "right": absent})),
        Ok(Value::Null)
    );
    assert!(run(json!({"kind": "coalesce", "operands": [unknown, three]})).is_err());
    assert_eq!(
        run(
            json!({"kind": "concat", "operands": [absent, {"kind": "literal", "value": {"type": "string", "value": "a"}}]})
        ),
        Ok(Value::Null)
    );
}

/// #561: a value computed from measured ones is off by no more than what the
/// arithmetic carries of their roundings, whatever it does with them.
#[test]
fn arithmetic_carries_the_rounding_of_measured_values() {
    let mut random = Random(561);
    let mut carried = 0;
    for case in 0..6000 {
        let expression = expression(tree(&mut random, 4));
        let names = ["a", "b", "c"];
        let points = names.map(|_| random.unit() * 6.0 - 3.0);
        let off = names.map(|_| random.one_of([1e-9, 1e-7, 1e-4]));
        // `c` states no rounding and was not measured.
        let mut context = Context::default();
        for index in 0..3 {
            let value = Value::number(points[index]);
            let value = if index == 2 {
                value
            } else {
                value.measured_within(Some(off[index]))
            };
            context.parameters.insert(names[index].into(), value);
        }
        let Ok(Value::Number { value, unit }) =
            evaluate(&expression, "value", &mut context).outcome
        else {
            continue;
        };
        let rounding = unit.stated_rounding().unwrap_or(0.0);
        if rounding > 1e3 {
            continue;
        }
        carried += u32::from(rounding > 0.0);
        for _ in 0..8 {
            let moved: BTreeMap<&str, f64> = (0..3)
                .map(|index| {
                    let within = random.unit() * 2.0 - 1.0;
                    let by = random.one_of([-1.0, 1.0, within]);
                    let by = if index == 2 { 0.0 } else { by * off[index] };
                    (names[index], points[index] + by)
                })
                .collect();
            let Some(result) = reference(&expression, &moved) else {
                continue;
            };
            let slack = 1e-9 * (1.0 + result.abs()) * 1e-3 + rounding * 1e-9;
            assert!(
                result >= value.lower - rounding - slack
                    && result <= value.upper + rounding + slack,
                "case {case}: {result} outside {value:?} by more than {rounding:e}: {expression:?}"
            );
        }
    }
    assert!(carried > 2000, "only {carried} carried a rounding");
}

/// A host's own service need not state a rounding: its measured share is held
/// to `1e-8` of itself as before, and a stated one to the statement alone.
#[test]
fn a_measured_share_without_a_statement_keeps_its_allowance() {
    let holds = |share: f64, rounding: Option<f64>| {
        let mut context = Context::default();
        let value = Value::number(share).measured_within(rounding);
        context.properties.insert("share".into(), value);
        let rule = expression(json!({"kind": "compare", "operator": "greaterThanOrEquals",
            "left": {"kind": "property", "propertySet": "axioval:measured", "property": "share"},
            "right": {"kind": "literal", "value": {"type": "number", "value": 0.5}}}));
        evaluate(&rule, "requirement", &mut context).outcome
    };
    for (off, rounding, held) in [
        (4e-9, None, true),
        (6e-9, None, false),
        (6e-9, Some(1e-8), true),
        (4e-9, Some(1e-9), false),
        (2e-8, Some(1e-8), false),
    ] {
        assert_eq!(
            holds(0.5 - off, rounding),
            Ok(Value::Boolean(held)),
            "{off:e} {rounding:?}"
        );
    }
}

/// A quotient of lengths carries their 2 nm over how long they are; a value
/// without a statement keeps what its dimension allows, and one whose
/// rounding swamps it is undecided near a limit.
#[test]
fn a_quotient_is_judged_within_the_rounding_of_its_lengths() {
    let ratio = |rise: f64, length: f64, limit: f64| {
        let mut context = Context::default();
        for (name, value) in [("rise", rise), ("length", length)] {
            let value = measured(value, value).measured();
            context.properties.insert(name.into(), value);
        }
        let read = |name: &str| json!({"kind": "property", "propertySet": "axioval:measured", "property": name});
        let rule = expression(json!({"kind": "compare", "operator": "lessThanOrEquals",
            "left": {"kind": "divide", "left": read("rise"), "right": read("length")},
            "right": {"kind": "literal", "value": {"type": "number", "value": limit}}}));
        evaluate(&rule, "requirement", &mut context).outcome
    };
    let limit = 0.06;
    for length in [0.15, 1.0, 8.0] {
        let off = 2e-9 * (1.0 + limit) / length;
        assert_eq!(
            ratio((limit + 0.9 * off) * length, length, limit),
            Ok(Value::Boolean(true))
        );
        assert_eq!(
            ratio((limit + 1.1 * off) * length, length, limit),
            Ok(Value::Boolean(false))
        );
    }
    assert!(ratio(0.06e-4, 1e-4, limit).is_err());
    assert_eq!(ratio(0.09e-4, 1e-4, limit), Ok(Value::Boolean(false)));
}

fn measured(lower: f64, upper: f64) -> Value {
    Value::quantity(
        Interval::new(lower, upper).unwrap(),
        QuantityDimension::Length,
    )
}

#[test]
fn a_straddling_comparison_is_not_evaluated_and_named() {
    let mut context = Context::default();
    context
        .properties
        .insert("extent_z".into(), measured(0.045, 0.055));
    let height = json!({"kind": "property", "propertySet": "axioval:measured", "property": "extent_z", "label": "pipe height"});
    let limit = |mm: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": mm, "unit": "mm"}});
    let rule = expression(json!({"kind": "and", "operands": [
        {"kind": "literal", "value": {"type": "boolean", "value": true}},
        {"kind": "compare", "operator": "lessThan", "left": height, "right": limit(50.0)}
    ]}));
    let evaluation = evaluate(&rule, "requirement", &mut context);
    let why = evaluation.outcome.unwrap_err();
    assert_eq!(why.path, "requirement.and[1]");
    assert!(matches!(why.reason, Reason::Straddles { .. }), "{why}");
    assert!(why.to_string().contains("0.045..0.055 m"), "{why}");
    assert_eq!(evaluation.reads.len(), 1);
    assert_eq!(evaluation.reads[0].path, "requirement.and[1].compare.left");
    // A 40 mm pipe is decided.
    context
        .properties
        .insert("extent_z".into(), measured(0.039, 0.041));
    let decided = evaluate(&rule, "requirement", &mut context);
    assert_eq!(decided.outcome, Ok(Value::Boolean(true)));
}

/// Comparisons decide through the one comparison every rule uses
/// (`axioval_engine::comparison`): dates on XML Schema's timeline, not by
/// how they are written, and a pattern compiled as written, its case
/// folded by the pattern itself.
#[test]
fn comparisons_decide_as_every_rule_decides() {
    let date = |text: &str| Value::Date(text.parse().unwrap());
    let compare = |operator: &str, left: Value, right: Value, case_sensitive: bool| {
        let mut context = Context::default();
        context.parameters.insert("left".into(), left);
        context.parameters.insert("right".into(), right);
        let rule = expression(json!({"kind": "compare", "operator": operator,
            "left": parameter("left"), "right": parameter("right"),
            "caseSensitive": case_sensitive}));
        evaluate(&rule, "requirement", &mut context).outcome
    };
    // The same instant written in two time zones.
    assert_eq!(
        compare(
            "equals",
            date("2026-09-28+12:00"),
            date("2026-09-27-12:00"),
            true
        ),
        Ok(Value::Boolean(true))
    );
    // A zoned and an unzoned date within 14 hours differ, and neither
    // precedes the other.
    assert_eq!(
        compare("equals", date("2026-09-28Z"), date("2026-09-28"), true),
        Ok(Value::Boolean(false))
    );
    let undecided = compare("lessThan", date("2026-09-28Z"), date("2026-09-28"), true);
    assert!(
        matches!(undecided, Err(ref why) if matches!(why.reason, Reason::Straddles { .. })),
        "{undecided:?}"
    );
    // `\D` is any non-digit, whatever the case.
    let text = |value: &str| Value::Text(value.into());
    assert_eq!(
        compare("matches", text("AB"), text("\\D+"), false),
        Ok(Value::Boolean(true))
    );
    assert_eq!(
        compare("matches", text("12"), text("\\D+"), false),
        Ok(Value::Boolean(false))
    );
    assert_eq!(
        compare("like", text("Fire-F90"), text("fire-*"), false),
        Ok(Value::Boolean(true))
    );
}

#[test]
fn an_undecided_if_is_not_evaluated_naming_its_condition() {
    let cover = |mm: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": mm, "unit": "mm"}});
    let condition = json!({"kind": "compare", "operator": "equals",
        "left": {"kind": "property", "property": "ExposureClass"},
        "right": {"kind": "literal", "value": {"type": "string", "value": "XC4"}}});
    let required = expression(json!({"kind": "if",
        "branches": [{"when": condition, "then": cover(40.0)}], "else": cover(25.0)}));
    let why = evaluate(&required, "required", &mut Context::default())
        .outcome
        .unwrap_err();
    assert_eq!(why.path, "required");
    let Reason::UndecidedCondition(inner) = &why.reason else {
        panic!("{why}");
    };
    assert_eq!(inner.path, "required.if.branches[0].when.compare.left");
    // Branches that agree decide even when the condition is not evaluated.
    let agreeing = expression(json!({"kind": "if",
        "branches": [{"when": condition, "then": cover(25.0)}], "else": cover(25.0)}));
    assert!(
        evaluate(&agreeing, "r", &mut Context::default())
            .outcome
            .is_ok()
    );
    // A stated class decides.
    let mut context = Context::default();
    context
        .properties
        .insert("ExposureClass".into(), Value::Text("XC4".into()));
    let Ok(Value::Number { value, .. }) = evaluate(&required, "r", &mut context).outcome else {
        panic!()
    };
    assert!(value.contains(0.04));
}

#[test]
fn arithmetic_failures_are_named() {
    let mut context = Context::default();
    context.parameters.insert(
        "zero".into(),
        Value::Number {
            value: Interval::new(-1.0, 1.0).unwrap(),
            unit: Unit::NONE,
        },
    );
    let one = json!({"kind": "literal", "value": {"type": "number", "value": 1.0}});
    let why = evaluate(
        &expression(json!({"kind": "divide", "left": one, "right": parameter("zero")})),
        "v",
        &mut context,
    )
    .outcome
    .unwrap_err();
    assert_eq!(why.reason, Reason::ZeroDivisor);
    let huge = json!({"kind": "literal", "value": {"type": "number", "value": f64::MAX}});
    let why = evaluate(
        &expression(json!({"kind": "multiply", "left": huge, "right": huge})),
        "v",
        &mut context,
    )
    .outcome
    .unwrap_err();
    assert_eq!(why.reason, Reason::Overflow);
}

#[test]
fn units_combine_and_slopes_convert() {
    let mut context = Context::default();
    let length =
        |m: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": m, "unit": "m"}});
    let area = evaluate(
        &expression(json!({"kind": "multiply", "left": length(2.0), "right": length(3.0)})),
        "v",
        &mut context,
    )
    .outcome
    .unwrap();
    assert_eq!(
        area,
        Value::quantity(Interval::point(6.0), QuantityDimension::Area)
    );
    let slope = expression(
        json!({"kind": "convertSlope", "from": "ratio", "to": "angle",
        "operand": {"kind": "divide", "left": length(1.0), "right": length(12.0)}}),
    );
    let Ok(Value::Number { value, unit }) = evaluate(&slope, "v", &mut context).outcome else {
        panic!()
    };
    assert_eq!(unit, Unit::RADIAN);
    assert!(value.contains((1.0f64 / 12.0).atan()));
    let mixed = expression(json!({"kind": "add", "left": length(1.0),
        "right": {"kind": "literal", "value": {"type": "number", "value": 1.0}}}));
    let why = evaluate(&mixed, "v", &mut context).outcome.unwrap_err();
    assert!(matches!(why.reason, Reason::Mismatch(_)), "{why}");
}

#[test]
fn floor_and_ceil_round_to_a_step_of_the_operands_unit_outward() {
    let number =
        |value: f64| json!({"kind": "literal", "value": {"type": "number", "value": value}});
    let integer =
        |value: i64| json!({"kind": "literal", "value": {"type": "integer", "value": value}});
    let metres = |value: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m"}});
    let run = |value: serde_json::Value, context: &mut Context| {
        evaluate(&expression(value), "v", context).outcome
    };
    let mut context = Context::default();

    // `ceil(4.2, 1)` is 5, typed a whole number.
    let ceil = json!({"kind": "ceil", "operand": number(4.2), "step": integer(1)});
    assert_eq!(run(ceil.clone(), &mut context), Ok(Value::number(5.0)));
    assert_eq!(
        check(&expression(ceil), "v", &Environment),
        Ok(Type::Integer)
    );

    // `floor(0.987 m, 0.01 m)` is 0.98 m, the literal's double.
    let floor = json!({"kind": "floor", "operand": metres(0.987), "step": metres(0.01)});
    let length = Unit::of(Some(QuantityDimension::Length));
    assert_eq!(
        run(floor.clone(), &mut context),
        Ok(Value::quantity(
            Interval::point(0.98),
            QuantityDimension::Length
        ))
    );
    assert_eq!(
        check(&expression(floor), "v", &Environment),
        Ok(Type::Number(length.clone()))
    );
    // A step in another written unit of the same dimension is the same.
    let millimetres =
        json!({"kind": "literal", "value": {"type": "quantity", "value": 10.0, "unit": "mm"}});
    assert_eq!(
        run(
            json!({"kind": "floor", "operand": metres(0.987), "step": millimetres}),
            &mut context
        ),
        Ok(Value::quantity(
            Interval::point(0.98),
            QuantityDimension::Length
        ))
    );

    // An interval [4.0, 4.2] rounded up is [4, 5]: each bound outward.
    context.parameters.insert(
        "spread".into(),
        Value::Number {
            value: Interval::new(4.0, 4.2).unwrap(),
            unit: Unit::NONE,
        },
    );
    assert_eq!(
        run(
            json!({"kind": "ceil", "operand": parameter("spread"), "step": integer(1)}),
            &mut context
        ),
        Ok(Value::Number {
            value: Interval::new(4.0, 5.0).unwrap(),
            unit: Unit::NONE
        })
    );
    assert_eq!(
        run(
            json!({"kind": "floor", "operand": parameter("spread"), "step": number(0.5)}),
            &mut context
        ),
        Ok(Value::Number {
            value: Interval::new(4.0, 4.0).unwrap(),
            unit: Unit::NONE
        })
    );

    // Without a step, whole numbers as before.
    assert_eq!(
        run(
            json!({"kind": "floor", "operand": number(2.7)}),
            &mut context
        ),
        Ok(Value::number(2.0))
    );
}

#[test]
fn floor_and_ceil_to_a_step_keep_null_and_refuse_other_units() {
    let number =
        |value: f64| json!({"kind": "literal", "value": {"type": "number", "value": value}});
    let integer =
        |value: i64| json!({"kind": "literal", "value": {"type": "integer", "value": value}});
    let metres = |value: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m"}});
    let run = |value: serde_json::Value, context: &mut Context| {
        evaluate(&expression(value), "v", context).outcome
    };
    let mut context = Context::default();

    // `null` stays `null`; units must agree; a step must be one positive
    // value.
    assert_eq!(
        run(
            json!({"kind": "ceil", "operand": {"kind": "null"}, "step": integer(1)}),
            &mut context
        ),
        Ok(Value::Null)
    );
    let why = run(
        json!({"kind": "ceil", "operand": metres(1.2), "step": integer(1)}),
        &mut context,
    )
    .unwrap_err();
    assert_eq!(why.path, "v");
    assert!(
        why.to_string().contains("rounds m up to a step of 1"),
        "{why}"
    );
    let (path, kind) =
        type_error(json!({"kind": "floor", "operand": metres(1.2), "step": number(0.5)}));
    assert_eq!(path, "requirement");
    assert!(
        matches!(kind, TypeErrorKind::UnitMismatch { .. }),
        "{kind:?}"
    );
    let why = run(
        json!({"kind": "floor", "operand": number(1.2), "step": number(0.0)}),
        &mut context,
    )
    .unwrap_err();
    assert_eq!(why.reason, Reason::Domain);

    // The text form takes the step as a second value.
    let parsed = axioval_engine::expression::parse_text("ceil(4.2, 1)").unwrap();
    assert_eq!(
        run(serde_json::to_value(&parsed).unwrap(), &mut context),
        Ok(Value::number(5.0))
    );
    assert!(axioval_engine::expression::parse_text("floor(1, 2, 3)").is_err());
}

#[test]
fn floor_and_ceil_to_a_step_hold_every_point_they_allow() {
    let mut random = Random(0x57E9);
    for _ in 0..2000 {
        let lower = random.unit() * 20.0 - 10.0;
        let upper = lower + random.unit() * 3.0;
        let point = lower + (upper - lower) * random.unit();
        let step = [0.25, 0.5, 1.0, 2.0][usize::try_from(random.below(4)).unwrap()];
        let mut context = Context::default();
        context.parameters.insert(
            "x".into(),
            Value::Number {
                value: Interval::new(lower, upper).unwrap(),
                unit: Unit::NONE,
            },
        );
        for (kind, exact) in [
            ("floor", (point / step).floor() * step),
            ("ceil", (point / step).ceil() * step),
        ] {
            let tree = expression(json!({"kind": kind, "operand": parameter("x"),
                "step": {"kind": "literal", "value": {"type": "number", "value": step}}}));
            let Ok(Value::Number { value, .. }) = evaluate(&tree, "v", &mut context).outcome else {
                panic!("{kind} of [{lower}, {upper}] by {step} is not evaluated");
            };
            assert!(
                value.contains(exact),
                "{kind}({point}, {step}) = {exact} lies outside {value:?}"
            );
        }
    }
}

/// Declared types: `Height` a length, `Class` text, `Load` unknown until read.
struct Environment;

impl TypeEnvironment for Environment {
    fn property(&self, set: Option<&str>, name: &str) -> Result<Type, String> {
        if set == Some(axioval_ir::MEASURED_SET) {
            return axioval_engine::expression::measured_type(name);
        }
        match name {
            "Height" => Ok(Type::Number(Unit::of(Some(QuantityDimension::Length)))),
            "Class" => Ok(Type::Text),
            "Load" => Ok(Type::Any),
            "External" => Ok(Type::Boolean),
            "Opened" => Ok(Type::Date),
            other => Err(format!("no property `{other}` is declared")),
        }
    }

    fn parameter(&self, name: &str) -> Result<Type, String> {
        match name {
            "count" => Ok(Type::Integer),
            "angle" => Ok(Type::Number(Unit::RADIAN)),
            other => Err(format!("no parameter `{other}` is declared")),
        }
    }
}

fn type_error(value: serde_json::Value) -> (String, TypeErrorKind) {
    let error = check(&expression(value), "requirement", &Environment).unwrap_err();
    (error.path, error.kind)
}

fn property(name: &str) -> serde_json::Value {
    json!({"kind": "property", "property": name})
}

#[test]
fn every_type_error_names_its_path() {
    let metre =
        json!({"kind": "literal", "value": {"type": "quantity", "value": 1.0, "unit": "m"}});
    let number = json!({"kind": "literal", "value": {"type": "number", "value": 1.0}});
    let text = json!({"kind": "literal", "value": {"type": "string", "value": "XC4"}});
    let ok = json!({"kind": "literal", "value": {"type": "boolean", "value": true}});
    let cases = [
        (
            json!({"kind": "and", "operands": [ok, ok, {"kind": "compare", "operator": "lessThan", "left": property("Height"), "right": number}]}),
            "requirement.and[2]",
            "UnitMismatch",
        ),
        (
            json!({"kind": "and", "operands": [ok, property("Nope")]}),
            "requirement.and[1]",
            "Unknown",
        ),
        (
            json!({"kind": "compare", "operator": "lessThan",
                "left": {"kind": "property", "propertySet": "axioval:measured", "property": "height"}, "right": metre}),
            "requirement.compare.left",
            "Unknown",
        ),
        (
            json!({"kind": "not", "operand": number}),
            "requirement.not.operand",
            "NotBoolean",
        ),
        (
            json!({"kind": "add", "left": text, "right": number}),
            "requirement.add.left",
            "NotNumeric",
        ),
        (
            json!({"kind": "length", "operand": number}),
            "requirement.length.operand",
            "NotText",
        ),
        (
            json!({"kind": "sin", "operand": metre}),
            "requirement.sin.operand",
            "NotAngle",
        ),
        (
            json!({"kind": "compare", "operator": "equals", "left": property("External"), "right": property("Opened")}),
            "requirement",
            "Mismatch",
        ),
        (
            json!({"kind": "sqrt", "operand": {"kind": "multiply", "left": metre, "right": {"kind": "multiply", "left": metre, "right": metre}}}),
            "requirement",
            "NoSquareRoot",
        ),
        (
            json!({"kind": "add", "left": {"kind": "literal", "value": {"type": "quantity", "value": 1.0, "unit": "parsec"}}, "right": metre}),
            "requirement.add.left",
            "InvalidUnit",
        ),
        (
            json!({"kind": "compare", "operator": "matches", "left": property("Class"), "right": {"kind": "literal", "value": {"type": "string", "value": "("}}}),
            "requirement.compare.right",
            "InvalidPattern",
        ),
        (
            json!({"kind": "if", "branches": [{"when": ok, "then": metre}], "else": number}),
            "requirement.if.else",
            "UnitMismatch",
        ),
        (
            json!({"kind": "coalesce", "operands": [text, ok]}),
            "requirement.coalesce[1]",
            "Mismatch",
        ),
    ];
    for (value, path, kind) in cases {
        let (found_path, found) = type_error(value.clone());
        assert_eq!(found_path, path, "{value}");
        assert!(format!("{found:?}").starts_with(kind), "{value}: {found:?}");
    }
    let requirement = expression(metre);
    let error = check_as(&requirement, "requirement", &Type::Boolean, &Environment).unwrap_err();
    assert_eq!(error.path, "requirement");
    assert!(matches!(error.kind, TypeErrorKind::Expected { .. }));
}

#[test]
fn well_typed_expressions_infer_their_types() {
    let infer = |value: serde_json::Value| check(&expression(value), "v", &Environment).unwrap();
    let metre =
        json!({"kind": "literal", "value": {"type": "quantity", "value": 1.0, "unit": "m"}});
    let area = Type::Number(Unit::of(Some(QuantityDimension::Area)));
    assert_eq!(
        infer(json!({"kind": "multiply", "left": property("Height"), "right": metre})),
        area
    );
    assert_eq!(
        infer(json!({"kind": "divide", "left": property("Height"), "right": metre})),
        Type::NUMBER
    );
    assert_eq!(
        infer(json!({"kind": "property", "propertySet": "axioval:measured", "property": "area"})),
        area
    );
    // A property of unknown type passes and is checked when read.
    assert_eq!(
        infer(json!({"kind": "add", "left": property("Load"), "right": metre})),
        Type::Number(Unit::of(Some(QuantityDimension::Length)))
    );
    assert_eq!(
        infer(json!({"kind": "add", "left": parameter("count"), "right": parameter("count")})),
        Type::Integer
    );
    assert_eq!(
        infer(json!({"kind": "tan", "operand": parameter("angle")})),
        Type::NUMBER
    );
    assert_eq!(
        infer(
            json!({"kind": "if", "branches": [{"when": property("External"), "then": metre}], "else": {"kind": "null"}})
        ),
        Type::Number(Unit::of(Some(QuantityDimension::Length)))
    );
}

#[test]
fn measured_member_fields_are_typed_inside_their_aggregate_only() {
    let field =
        |name: &str| json!({"kind": "property", "propertySet": "axioval:member", "property": name});
    let over = |value: serde_json::Value| {
        json!({"kind": "aggregate", "function": "max", "over": {"kind": "measured", "name": "steps"},
            "value": value})
    };
    let length = Type::Number(Unit::of(Some(QuantityDimension::Length)));
    let infer = |value: serde_json::Value| check(&expression(value), "v", &Environment);
    assert_eq!(infer(over(field("riser"))).unwrap(), length);
    let truth = json!({"kind": "aggregate", "function": "none",
        "over": {"kind": "measured", "name": "steps"}, "value": field("open_riser")});
    assert_eq!(infer(truth).unwrap(), Type::Boolean);
    // Outside the aggregate, and a field the list does not state.
    let error = infer(field("riser")).unwrap_err();
    assert!(
        format!("{:?}", error.kind).contains("only inside an aggregate"),
        "{error:?}"
    );
    let error = infer(over(field("slope"))).unwrap_err();
    assert_eq!(error.path, "v.aggregate.value");
    assert!(format!("{:?}", error.kind).contains("`steps` members state no `slope`"));
    // A nested aggregate over objects reads no member.
    let nested = over(json!({"kind": "aggregate", "function": "max",
        "over": {"kind": "path", "path": ["Hosts"]}, "value": field("riser")}));
    assert!(infer(nested).is_err());
    // Measured members take no `where`, and only a known list.
    let filtered: Result<Expression, _> = serde_json::from_value(json!({"kind": "aggregate",
        "function": "count", "over": {"kind": "measured", "name": "steps"},
        "where": {"kind": "all"}}));
    let error = filtered.unwrap().validate().unwrap_err().to_string();
    assert!(error.contains("takes no `where`"), "{error}");
    let unknown: Expression = serde_json::from_value(json!({"kind": "aggregate",
        "function": "count", "over": {"kind": "measured", "name": "treads"}}))
    .unwrap();
    assert!(
        unknown
            .validate()
            .unwrap_err()
            .to_string()
            .contains("no measured member list")
    );
}

/// Members handed to an aggregate as stated: membership and value, the
/// text `not evaluated` standing for a value not evaluated.
struct Members(Vec<(bool, Value)>);

/// A member value not evaluated, as [`Members`] reads it.
fn not_evaluated() -> Value {
    Value::Text("not evaluated".into())
}

impl ExpressionContext for Members {
    fn property(&mut self, _: Option<&str>, name: &str) -> Leaf {
        Leaf::unreadable(format!("`{name}` is not read here"))
    }

    fn parameter(&mut self, name: &str) -> Leaf {
        Leaf::unreadable(format!("`{name}` is unknown"))
    }

    fn members(
        &mut self,
        _: &axioval_ir::contract::AggregateSource,
        _: Option<&axioval_ir::contract::Selector>,
        _: Option<&Expression>,
        _: &str,
    ) -> Result<Vec<axioval_engine::expression::Member>, String> {
        Ok(self
            .0
            .iter()
            .map(|(certain, value)| axioval_engine::expression::Member {
                certain: *certain,
                value: if *value == not_evaluated() {
                    Err(axioval_engine::expression::NotEvaluated {
                        path: "a.aggregate.value".into(),
                        label: None,
                        reason: Reason::Unreadable("a member's value".into()),
                    })
                } else {
                    Ok(value.clone())
                },
                evidence: Vec::new(),
            })
            .collect())
    }
}

fn aggregate(function: &str, members: Vec<(bool, Value)>) -> Result<Value, Reason> {
    let mut node = json!({"kind": "aggregate", "function": function,
        "over": {"kind": "path", "path": ["Hosts"]}});
    if function != "count" {
        node["value"] = json!({"kind": "null"});
    }
    evaluate(&expression(node), "a", &mut Members(members))
        .outcome
        .map_err(|why| why.reason)
}

#[test]
fn aggregates_widen_over_undecided_members_and_follow_kleene_logic() {
    let number = |value: f64| Value::number(value);
    let interval = |lower: f64, upper: f64| Value::Number {
        value: Interval::new(lower, upper).unwrap(),
        unit: Unit::NONE,
    };
    let members = || {
        vec![
            (true, number(2.0)),
            (true, number(5.0)),
            (false, number(3.0)),
        ]
    };
    assert_eq!(aggregate("count", members()), Ok(interval(2.0, 3.0)));
    assert_eq!(aggregate("sum", members()), Ok(interval(7.0, 10.0)));
    assert_eq!(aggregate("min", members()), Ok(number(2.0)));
    assert_eq!(aggregate("max", members()), Ok(number(5.0)));
    assert_eq!(
        aggregate("average", members()),
        Err(Reason::UndecidedMembers(1))
    );
    let lower = vec![(true, number(2.0)), (false, number(1.0))];
    assert_eq!(aggregate("min", lower), Ok(interval(1.0, 2.0)));
    assert_eq!(
        aggregate("distinctCount", members()),
        Ok(interval(2.0, 3.0))
    );
    assert_eq!(
        aggregate("average", vec![(true, number(2.0)), (true, number(4.0))]),
        Ok(number(3.0))
    );
    assert_eq!(aggregate("sum", Vec::new()), Ok(number(0.0)));
    assert_eq!(aggregate("max", Vec::new()), Ok(Value::Null));
    // Kleene logic over membership and truth.
    let truth = Value::Boolean;
    let cases = [
        (
            "any",
            vec![(true, truth(false)), (false, truth(true))],
            Err(Reason::UndecidedMembers(1)),
        ),
        (
            "any",
            vec![(true, truth(true)), (false, truth(false))],
            Ok(truth(true)),
        ),
        (
            "all",
            vec![(true, truth(true)), (false, truth(false))],
            Err(Reason::UndecidedMembers(1)),
        ),
        (
            "all",
            vec![(true, truth(true)), (false, truth(true))],
            Ok(truth(true)),
        ),
        ("all", vec![(false, truth(false))], Ok(truth(false))),
        ("all", Vec::new(), Ok(truth(false))),
        ("none", Vec::new(), Ok(truth(true))),
        ("none", vec![(false, truth(false))], Ok(truth(true))),
    ];
    for (function, members, expected) in cases {
        assert_eq!(
            aggregate(function, members.clone()),
            expected,
            "{function} {members:?}"
        );
    }
}

#[test]
fn aggregates_over_true_false_null_and_not_evaluated_members() {
    let state = |state: char| match state {
        'T' => Value::Boolean(true),
        'F' => Value::Boolean(false),
        'N' => Value::Null,
        '1' => Value::number(1.0),
        '2' => Value::number(2.0),
        _ => not_evaluated(),
    };
    let short = |outcome: Result<Value, Reason>| match outcome {
        Ok(Value::Boolean(true)) => "T".to_owned(),
        Ok(Value::Boolean(false)) => "F".to_owned(),
        Ok(Value::Null) => "N".to_owned(),
        Ok(Value::Number { value, .. }) if value.is_point() => value.lower.to_string(),
        Ok(other) => panic!("{other:?}"),
        Err(_) => "U".to_owned(),
    };
    // Every member certain, written as one character each; `""` is none.
    let cases = [
        ("any", "", "F"),
        ("any", "T", "T"),
        ("any", "F", "F"),
        ("any", "N", "N"),
        ("any", "U", "U"),
        ("any", "FN", "N"),
        ("any", "TN", "T"),
        ("any", "NU", "U"),
        ("any", "TU", "T"),
        ("all", "", "F"),
        ("all", "T", "T"),
        ("all", "F", "F"),
        ("all", "N", "N"),
        ("all", "U", "U"),
        ("all", "TN", "N"),
        ("all", "FN", "F"),
        ("all", "NU", "U"),
        ("all", "FU", "F"),
        ("none", "", "T"),
        ("none", "T", "F"),
        ("none", "F", "T"),
        ("none", "N", "N"),
        ("none", "U", "U"),
        ("none", "FN", "N"),
        ("none", "TN", "F"),
        ("count", "", "0"),
        ("count", "N", "1"),
        ("count", "TFNU", "4"),
        ("sum", "", "0"),
        ("sum", "12", "3"),
        ("sum", "1N", "N"),
        ("sum", "1U", "U"),
        ("sum", "NU", "N"),
        ("min", "", "N"),
        ("min", "12", "1"),
        ("min", "1N", "N"),
        ("min", "1U", "U"),
        ("max", "", "N"),
        ("max", "2N", "N"),
        ("average", "", "N"),
        ("average", "12", "1.5"),
        ("average", "1N", "N"),
        ("distinctCount", "", "0"),
        ("distinctCount", "11", "1"),
        ("distinctCount", "1N", "N"),
        ("distinctCount", "1U", "U"),
    ];
    for (function, members, expected) in cases {
        let listed = members
            .chars()
            .map(|member| (true, state(member)))
            .collect();
        assert_eq!(
            short(aggregate(function, listed)),
            expected,
            "{function} over {members:?}"
        );
    }
    // A `null` member whose membership is undecided leaves the result
    // depending on it.
    assert_eq!(
        aggregate("sum", vec![(true, state('1')), (false, state('N'))]),
        Err(Reason::UndecidedMembers(1))
    );
    assert_eq!(
        aggregate("any", vec![(true, state('F')), (false, state('N'))]),
        Err(Reason::UndecidedMembers(1))
    );
    assert_eq!(
        aggregate("any", vec![(true, state('N')), (false, state('F'))]),
        Ok(Value::Null)
    );
}

#[test]
fn an_explanation_keeps_the_deciding_path_and_bounds_the_rest() {
    let mut context = Context::default();
    context.parameters.insert("a".into(), Value::number(1.0));
    // Seventy-odd steps that hold, then one that fails.
    let mut operands: Vec<serde_json::Value> = (0..70)
        .map(|_| json!({"kind": "isDefined", "operand": parameter("a")}))
        .collect();
    operands.push(json!({"kind": "compare", "operator": "greaterThan",
        "left": parameter("a"), "right": {"kind": "literal", "value": {"type": "number", "value": 2.0}}}));
    let evaluation = evaluate(
        &expression(json!({"kind": "and", "operands": operands})),
        "r",
        &mut context,
    );
    assert_eq!(evaluation.outcome, Ok(Value::Boolean(false)));
    let explanation = evaluation.explain("r.and[70]");
    assert!(explanation.truncated);
    assert_eq!(
        explanation.entries.len(),
        axioval_ir::MAX_EXPLANATION_ENTRIES
    );
    let deciding: Vec<&str> = explanation
        .deciding()
        .map(|step| step.path.as_str())
        .collect();
    assert_eq!(
        deciding,
        [
            "r.and[70].compare.left",
            "r.and[70].compare.right",
            "r.and[70]",
            "r"
        ]
    );
}

/// A random tree over most kinds, its leaves of mixed types, so most trees
/// are ill-typed somewhere.
fn any_tree(random: &mut Random, depth: u32) -> serde_json::Value {
    let leaves = [
        json!({"kind": "literal", "value": {"type": "number", "value": 2.5}}),
        json!({"kind": "literal", "value": {"type": "integer", "value": -3}}),
        json!({"kind": "literal", "value": {"type": "quantity", "value": 4.0, "unit": "m"}}),
        json!({"kind": "literal", "value": {"type": "string", "value": "XC4"}}),
        json!({"kind": "literal", "value": {"type": "boolean", "value": true}}),
        json!({"kind": "null"}),
        parameter("a"),
        parameter("unknown"),
        json!({"kind": "property", "property": "Height"}),
    ];
    if depth == 0 || random.below(3) == 0 {
        return leaves[usize::try_from(random.below(leaves.len() as u64)).unwrap()].clone();
    }
    let mut next = || any_tree(random, depth - 1);
    let (a, b, c) = (next(), next(), next());
    let comparison = [
        "equals",
        "notEquals",
        "lessThan",
        "greaterThanOrEquals",
        "like",
        "matches",
        "contains",
    ];
    match random.below(26) {
        0 => json!({"kind": "and", "operands": [a, b]}),
        1 => json!({"kind": "or", "operands": [a, b, c]}),
        2 => json!({"kind": "not", "operand": a}),
        3 => json!({"kind": "implies", "antecedent": a, "consequent": b}),
        4 => {
            json!({"kind": "compare", "operator": comparison[usize::try_from(random.below(7)).unwrap()], "left": a, "right": b})
        }
        5 => json!({"kind": "between", "operand": a, "low": b, "high": c}),
        6 => json!({"kind": "oneOf", "operand": a, "values": [b, c]}),
        7 => json!({"kind": "if", "branches": [{"when": a, "then": b}], "else": c}),
        8 => json!({"kind": "coalesce", "operands": [a, b]}),
        9 => json!({"kind": "add", "left": a, "right": b}),
        10 => json!({"kind": "divide", "left": a, "right": b}),
        11 => json!({"kind": "multiply", "left": a, "right": b}),
        12 => json!({"kind": "min", "operands": [a, b]}),
        13 => json!({"kind": "round", "operand": a, "step": b}),
        14 => json!({"kind": "sqrt", "operand": a}),
        15 => json!({"kind": "tan", "operand": a}),
        16 => json!({"kind": "atan2", "y": a, "x": b}),
        17 => json!({"kind": "convertSlope", "operand": a, "from": "angle", "to": "percent"}),
        18 => json!({"kind": "concat", "operands": [a, b]}),
        19 => json!({"kind": "length", "operand": a}),
        20 => json!({"kind": "isDefined", "operand": a}),
        21 => json!({"kind": "power", "base": a, "exponent": b}),
        22 => json!({"kind": "exp", "operand": a}),
        23 => json!({"kind": "ln", "operand": a}),
        24 => json!({"kind": "log10", "operand": a}),
        _ => json!({"kind": "xor", "left": a, "right": b}),
    }
}

#[test]
fn fuzzing_trees_never_panics_and_never_yields_an_unsound_interval() {
    let mut random = Random(0xF022);
    for _ in 0..3000 {
        let tree: Expression = serde_json::from_value(any_tree(&mut random, 4)).unwrap();
        let _ = tree.validate();
        let _ = check(&tree, "fuzz", &Environment);
        let mut context = Context::default();
        context.parameters.insert(
            "a".into(),
            Value::Number {
                value: Interval::new(-1.0, 2.0).unwrap(),
                unit: Unit::NONE,
            },
        );
        context
            .properties
            .insert("Height".into(), measured(0.5, 0.75));
        let evaluation = evaluate(&tree, "fuzz", &mut context);
        if let Ok(Value::Number { value, .. }) = evaluation.outcome {
            assert!(value.lower <= value.upper, "{value:?}");
            assert!(
                value.lower.is_finite() && value.upper.is_finite(),
                "{value:?}"
            );
        }
        // Every explanation keeps its deciding path whole.
        let explanation = evaluation.explain("fuzz");
        assert!(explanation.entries.len() <= evaluation.trace.len());
    }
}

#[test]
fn fuzzing_text_never_panics() {
    use axioval_engine::expression::parse_text;
    let pieces = [
        "area", " ", "+", "-", "×", "÷", "(", ")", ",", "2", "3.5", " m", " EUR/m²", "e", "min",
        "max", "if", "and", "or", "not", "==", "<=", "\"", "office", "≥", "round", "^", "²", "·",
        "power", "ln",
    ];
    let mut random = Random(0x7E87);
    let mut parsed = 0;
    for _ in 0..5000 {
        let text: String = (0..random.below(14))
            .map(|_| pieces[usize::try_from(random.below(pieces.len() as u64)).unwrap()])
            .collect();
        if let Ok(tree) = parse_text(&text) {
            parsed += 1;
            let _ = tree.validate();
            let _ = check(&tree, "text", &Environment);
            let _ = evaluate(&tree, "text", &mut Context::default());
        }
    }
    assert!(parsed > 100, "only {parsed} texts parsed");
}

#[test]
fn in_unit_restates_a_value_checked_by_dimension() {
    let quantity = |value: f64, unit: &str| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": unit}});
    let in_unit = |operand: serde_json::Value, unit: &str| json!({"kind": "inUnit", "operand": operand, "unit": unit});
    let run = |value: serde_json::Value| {
        let evaluation = evaluate(&expression(value), "v", &mut Context::default());
        let shown = evaluation.trace.last().and_then(|step| step.value.clone());
        (evaluation.outcome, shown)
    };
    // The same value, shown in the unit.
    let (outcome, shown) = run(in_unit(quantity(0.3, "m"), "mm"));
    assert_eq!(
        outcome,
        Ok(Value::quantity(
            Interval::point(0.3),
            QuantityDimension::Length
        ))
    );
    assert_eq!(shown.as_deref(), Some("300 mm"));
    let (_, shown) = run(in_unit(quantity(1.25, "m"), "cm"));
    assert_eq!(shown.as_deref(), Some("125 cm"));
    let ratio = json!({"kind": "literal", "value": {"type": "number", "value": 0.05}});
    let (outcome, shown) = run(in_unit(ratio, "%"));
    assert_eq!(outcome, Ok(Value::number(0.05)));
    assert_eq!(shown.as_deref(), Some("5 %"));
    // A restated value compares with a literal in any unit of its dimension.
    let compared = json!({"kind": "compare", "operator": "lessThan",
        "left": in_unit(quantity(300.0, "mm"), "cm"), "right": quantity(0.31, "m")});
    assert_eq!(run(compared).0, Ok(Value::Boolean(true)));
    // `null` stays `null`; another dimension is not evaluated when read.
    assert_eq!(
        run(in_unit(json!({"kind": "null"}), "mm")).0,
        Ok(Value::Null)
    );
    let mut context = Context::default();
    context.parameters.insert("a".into(), Value::number(3.0));
    let why = evaluate(
        &expression(in_unit(parameter("a"), "mm")),
        "v",
        &mut context,
    )
    .outcome
    .unwrap_err();
    assert!(matches!(why.reason, Reason::Mismatch(_)), "{why}");
    // The type checker checks the dimension where it is known.
    let typed = check(
        &expression(in_unit(property("Load"), "mm")),
        "v",
        &Environment,
    );
    assert_eq!(
        typed,
        Ok(Type::Number(Unit::of(Some(QuantityDimension::Length))))
    );
    let (path, kind) = type_error(in_unit(property("Height"), "m2"));
    assert_eq!(path, "requirement");
    assert!(
        matches!(
            kind,
            TypeErrorKind::UnitMismatch {
                operation: "restates",
                ..
            }
        ),
        "{kind:?}"
    );
    let (_, kind) = type_error(in_unit(property("Height"), "parsec"));
    assert!(matches!(kind, TypeErrorKind::InvalidUnit(_)), "{kind:?}");
    let blank: Expression = serde_json::from_value(json!({"kind": "inUnit",
        "operand": quantity(1.0, "m"), "unit": " "}))
    .unwrap();
    assert!(blank.validate().is_err());
}

#[test]
fn a_sum_over_no_member_is_zero_in_its_members_unit() {
    let at_most = |value: serde_json::Value| {
        expression(json!({"kind": "compare", "operator": "lessThanOrEquals",
            "left": {"kind": "aggregate", "function": "sum",
                "over": {"kind": "path", "path": ["Hosts"]}, "value": value},
            "right": {"kind": "literal", "value": {"type": "quantity", "value": 3.0, "unit": "m"}}}))
    };
    let measured =
        json!({"kind": "property", "propertySet": "axioval:measured", "property": "extent_z"});
    let restated = json!({"kind": "inUnit", "operand": property("Load"), "unit": "mm"});
    for value in [measured, restated] {
        let requirement = at_most(value.clone());
        assert_eq!(
            check(&requirement, "requirement", &Environment),
            Ok(Type::Boolean)
        );
        let evaluation = evaluate(&requirement, "requirement", &mut Members(Vec::new()));
        assert_eq!(evaluation.outcome, Ok(Value::Boolean(true)), "{value}");
        let sum = evaluation
            .trace
            .iter()
            .find(|step| step.kind == "aggregate")
            .and_then(|step| step.value.clone());
        assert_eq!(sum.as_deref(), Some("0 m"));
    }
    // A value whose unit only a read can tell sums to a plain zero, which
    // a length does not compare with: `inUnit` states the unit.
    let unread = evaluate(
        &at_most(property("Load")),
        "requirement",
        &mut Members(Vec::new()),
    );
    assert!(matches!(
        unread.outcome.map_err(|why| why.reason),
        Err(Reason::Mismatch(_))
    ));
}

/// Members handed to an `argmin` or `argmax` as stated: membership, `by`,
/// `value` and name, [`not_evaluated`] standing for a value not evaluated;
/// and the members it chose.
struct Ranking(Vec<(bool, Value, Value, &'static str)>, Vec<usize>);

impl ExpressionContext for Ranking {
    fn property(&mut self, _: Option<&str>, name: &str) -> Leaf {
        Leaf::unreadable(format!("`{name}` is not read here"))
    }

    fn parameter(&mut self, name: &str) -> Leaf {
        Leaf::unreadable(format!("`{name}` is unknown"))
    }

    fn ranked_members(
        &mut self,
        _: &axioval_ir::contract::AggregateSource,
        _: Option<&axioval_ir::contract::Selector>,
        (_, by_path): (&Expression, &str),
        (_, value_path): (&Expression, &str),
    ) -> Result<Vec<axioval_engine::expression::Ranked>, String> {
        let read = |value: &Value, path: &str| {
            if *value == not_evaluated() {
                Err(axioval_engine::expression::NotEvaluated {
                    path: path.into(),
                    label: None,
                    reason: Reason::Unreadable(format!("{path} cannot be read")),
                })
            } else {
                Ok(value.clone())
            }
        };
        Ok(self
            .0
            .iter()
            .map(
                |(certain, by, value, name)| axioval_engine::expression::Ranked {
                    certain: *certain,
                    by: read(by, by_path),
                    value: read(value, value_path),
                    evidence: Vec::new(),
                    value_evidence: Vec::new(),
                    name: (*name).to_owned(),
                },
            )
            .collect())
    }

    fn chosen(&mut self, chosen: &[usize]) {
        self.1 = chosen.to_vec();
    }
}

/// `kind` (`argmin`, `argmax`) over `members`: its outcome, the members it
/// chose and how it names them.
fn extreme(
    kind: &str,
    members: Vec<(bool, Value, Value, &'static str)>,
) -> (Result<Value, Reason>, Vec<usize>, Vec<String>) {
    let node = json!({"kind": kind, "over": {"kind": "path", "path": ["Faces"]},
        "by": {"kind": "null"}, "value": {"kind": "null"}});
    let mut context = Ranking(members, vec![usize::MAX]);
    let evaluation = evaluate(&expression(node), "e", &mut context);
    let named = evaluation
        .reads
        .iter()
        .find_map(|read| match &read.source {
            axioval_engine::expression::Source::Extreme { chosen, .. } => Some(chosen.clone()),
            _ => None,
        })
        .unwrap();
    (
        evaluation.outcome.map_err(|why| why.reason),
        context.1,
        named,
    )
}

fn degrees(lower: f64, upper: f64) -> Value {
    Value::Number {
        value: Interval::new(lower.to_radians(), upper.to_radians()).unwrap(),
        unit: Unit::RADIAN,
    }
}

/// #352: three faces of slopes 20°, 35° and [34°, 36°]: both the second and
/// the third may be the steepest, and are chosen and named; read of them,
/// their slopes give the interval holding both, and texts they do not
/// share leave the value not evaluated. The least is the first alone.
#[test]
fn argmax_chooses_every_member_that_may_be_the_greatest() {
    let text = |text: &str| Value::Text(text.into());
    let faces = |value: &dyn Fn(usize) -> Value| {
        vec![
            (true, degrees(20.0, 20.0), value(0), "face a"),
            (true, degrees(35.0, 35.0), value(1), "face b"),
            (true, degrees(34.0, 36.0), value(2), "face c"),
        ]
    };
    let slopes = [
        degrees(20.0, 20.0),
        degrees(35.0, 35.0),
        degrees(34.0, 36.0),
    ];
    let (outcome, chosen, named) = extreme("argmax", faces(&|index| slopes[index].clone()));
    assert_eq!(chosen, vec![1, 2]);
    assert_eq!(named, vec!["face b", "face c"]);
    let Ok(Value::Number { value, unit }) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(unit, Unit::RADIAN);
    assert!(value.lower <= 34f64.to_radians() && value.upper >= 36f64.to_radians());
    assert!(value.lower > 33.9f64.to_radians() && value.upper < 36.1f64.to_radians());
    // Their names differ: either may be the steepest.
    let faces_named = ["a", "b", "c"];
    let (outcome, chosen, named) = extreme("argmax", faces(&|index| text(faces_named[index])));
    assert_eq!(outcome, Err(Reason::UndecidedExtreme(2)));
    assert_eq!(chosen, Vec::<usize>::new());
    assert_eq!(named, Vec::<String>::new());
    // A value both state decides.
    let coverings = ["tiles", "slate", "slate"];
    let (outcome, chosen, _) = extreme("argmax", faces(&|index| text(coverings[index])));
    assert_eq!((outcome, chosen), (Ok(text("slate")), vec![1, 2]));
    // The least slope is the first face's alone.
    let (outcome, chosen, named) = extreme("argmin", faces(&|index| text(coverings[index])));
    assert_eq!((outcome, chosen), (Ok(text("tiles")), vec![0]));
    assert_eq!(named, vec!["face a"]);
}

/// Undecided membership, `by` not evaluated and `null` follow the
/// aggregates: an undecided member may be chosen but bounds none, a `by`
/// not evaluated may be the extreme and decides only where values agree,
/// and `null` never mixes with not evaluated.
#[test]
fn argmax_over_undecided_unread_and_null_members() {
    let text = |text: &str| Value::Text(text.into());
    let sure = |by: Value, value: Value| (true, by, value, "sure");
    let maybe = |by: Value, value: Value| (false, by, value, "maybe");
    let slope = |value: f64| degrees(value, value);
    // An undecided member steeper than the sure ones may be the steepest;
    // a flatter one cannot be.
    let (outcome, chosen, _) = extreme(
        "argmax",
        vec![sure(slope(30.0), text("x")), maybe(slope(40.0), text("x"))],
    );
    assert_eq!((outcome, chosen), (Ok(text("x")), vec![0, 1]));
    let (outcome, chosen, _) = extreme(
        "argmax",
        vec![sure(slope(30.0), text("x")), maybe(slope(10.0), text("y"))],
    );
    assert_eq!((outcome, chosen), (Ok(text("x")), vec![0]));
    let (outcome, _, _) = extreme(
        "argmax",
        vec![sure(slope(30.0), text("x")), maybe(slope(40.0), text("y"))],
    );
    assert_eq!(outcome, Err(Reason::UndecidedExtreme(2)));
    // Only undecided members: there may be none.
    let (outcome, _, _) = extreme("argmax", vec![maybe(slope(40.0), text("x"))]);
    assert_eq!(outcome, Err(Reason::UndecidedMembers(1)));
    // No member at all is `null`.
    assert_eq!(extreme("argmax", Vec::new()).0, Ok(Value::Null));
    // A `by` not evaluated may be the steepest: the value stands where it
    // agrees, otherwise its own reason leaves it open.
    let (outcome, chosen, _) = extreme(
        "argmax",
        vec![
            sure(slope(30.0), text("x")),
            sure(not_evaluated(), text("x")),
        ],
    );
    assert_eq!((outcome, chosen), (Ok(text("x")), vec![0, 1]));
    let (outcome, _, _) = extreme(
        "argmax",
        vec![
            sure(slope(30.0), text("x")),
            sure(not_evaluated(), text("y")),
        ],
    );
    assert!(
        matches!(&outcome, Err(Reason::Unreadable(why)) if why.contains("e.argmax.by")),
        "{outcome:?}"
    );
    // A chosen member's value not evaluated leaves it open; an unchosen
    // one's does not.
    let (outcome, _, _) = extreme(
        "argmax",
        vec![
            sure(slope(30.0), not_evaluated()),
            sure(slope(10.0), text("x")),
        ],
    );
    assert!(matches!(outcome, Err(Reason::Unreadable(_))), "{outcome:?}");
    let (outcome, _, _) = extreme(
        "argmax",
        vec![
            sure(slope(30.0), text("x")),
            sure(slope(10.0), not_evaluated()),
        ],
    );
    assert_eq!(outcome, Ok(text("x")));
    // A sure member stating no `by` makes it `null`, whatever the others;
    // an undecided one leaves it open.
    let (outcome, chosen, _) = extreme(
        "argmax",
        vec![sure(slope(30.0), text("x")), sure(Value::Null, text("y"))],
    );
    assert_eq!((outcome, chosen), (Ok(Value::Null), vec![]));
    let (outcome, _, _) = extreme(
        "argmax",
        vec![sure(slope(30.0), text("x")), maybe(Value::Null, text("y"))],
    );
    assert_eq!(outcome, Err(Reason::UndecidedMembers(1)));
    // Chosen values `null` beside a value disagree; all `null` is `null`.
    let (outcome, _, _) = extreme(
        "argmax",
        vec![sure(slope(30.0), Value::Null), sure(slope(30.0), text("x"))],
    );
    assert_eq!(outcome, Err(Reason::UndecidedExtreme(2)));
    let (outcome, _, _) = extreme(
        "argmax",
        vec![
            sure(slope(30.0), Value::Null),
            sure(slope(30.0), Value::Null),
        ],
    );
    assert_eq!(outcome, Ok(Value::Null));
    // A `by` that is no number.
    let (outcome, _, _) = extreme("argmax", vec![sure(text("steep"), text("x"))]);
    assert!(matches!(outcome, Err(Reason::Mismatch(_))), "{outcome:?}");
}

#[test]
fn argmax_is_typed_by_its_value_and_ranks_by_a_number() {
    let node = |by: serde_json::Value| {
        json!({"kind": "argmax", "over": {"kind": "path", "path": ["Faces"]},
            "by": by, "value": property("Class")})
    };
    assert_eq!(
        check(&expression(node(property("Height"))), "v", &Environment).unwrap(),
        Type::Text
    );
    let error = check(&expression(node(property("Class"))), "v", &Environment).unwrap_err();
    assert_eq!(error.path, "v.argmax.by");
    // A filter is checked in the outer scope, at its own path.
    let filtered = json!({"kind": "argmin", "over": {"kind": "path", "path": ["Faces"]},
        "where": {"kind": "expression", "expression": property("Class")},
        "by": property("Height"), "value": property("Class")});
    let error = check(&expression(filtered), "v", &Environment).unwrap_err();
    assert_eq!(error.path, "v.argmin.where");
}

/// What the type checker cannot see, a temperature known only when read,
/// is refused when evaluated: a limit in degrees Celsius is never compared
/// with a difference, nor added or scaled.
#[test]
fn a_celsius_literal_is_never_taken_for_a_difference() {
    let kelvin = |value: f64| Value::Number {
        value: Interval::point(value),
        unit: axioval_engine::expression::parse_unit("K").unwrap().1,
    };
    let mut context = Context::default();
    context.parameters.insert("inner".into(), kelvin(293.15));
    context.parameters.insert("outer".into(), kelvin(263.15));
    let literal = |value: f64, unit: &str| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": unit}});
    let compared = |left: &serde_json::Value, right: &serde_json::Value| json!({"kind": "compare", "operator": "lessThanOrEquals", "left": left, "right": right});
    let (inner, outer) = (parameter("inner"), parameter("outer"));
    let spread = json!({"kind": "subtract", "left": inner, "right": outer});
    let mut outcome = |node: serde_json::Value| {
        evaluate(&expression(node), "v", &mut context)
            .outcome
            .map_err(|why| why.reason)
    };
    let yes = Ok(Value::Boolean(true));
    assert_eq!(outcome(compared(&inner, &literal(20.0, "°C"))), yes);
    assert_eq!(outcome(compared(&spread, &literal(30.0, "K"))), yes);
    // 20 °C and the 30 K between the rooms.
    let raised = json!({"kind": "add", "left": literal(-10.0, "°C"), "right": spread});
    assert_eq!(outcome(compared(&inner, &raised)), yes);
    // 30 °C would be 303.15 K, and the comparison hold for every room.
    for refused in [
        compared(&spread, &literal(30.0, "°C")),
        json!({"kind": "max", "operands": [spread, literal(5.0, "°C")]}),
        json!({"kind": "add", "left": inner, "right": literal(5.0, "°C")}),
        json!({"kind": "divide", "left": literal(20.0, "°C"), "right": inner}),
        json!({"kind": "negate", "operand": literal(20.0, "°C")}),
        json!({"kind": "floor", "operand": literal(20.5, "°C")}),
        json!({"kind": "inUnit", "operand": inner, "unit": "°C"}),
    ] {
        let why = outcome(refused.clone()).unwrap_err();
        assert!(
            matches!(&why, Reason::Mismatch(why) if why.contains("`K`")),
            "{refused}: {why:?}"
        );
    }
}

/// Powers, exponentials and logarithms (#587).
#[test]
#[allow(clippy::too_many_lines)] // One table of cases.
fn powers_and_logarithms_take_the_units_they_define() {
    use axioval_engine::expression::parse_text;
    let quantity = |value: f64, unit: &str| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": unit}});
    let number =
        |value: f64| json!({"kind": "literal", "value": {"type": "number", "value": value}});
    let power = |base: serde_json::Value, exponent: serde_json::Value| json!({"kind": "power", "base": base, "exponent": exponent});
    let run = |value: serde_json::Value| {
        evaluate(&expression(value), "v", &mut Context::default()).outcome
    };
    let metres = |value: f64, dimension: QuantityDimension| {
        Ok(Value::quantity(Interval::point(value), dimension))
    };
    assert_eq!(
        run(power(quantity(3.0, "m"), number(2.0))),
        metres(9.0, QuantityDimension::Area)
    );
    assert_eq!(
        run(power(quantity(16.0, "m²"), number(1.5))),
        metres(64.0, QuantityDimension::Volume)
    );
    let minus = |value: f64| json!({"kind": "negate", "operand": number(value)});
    assert_eq!(
        run(power(quantity(4.0, "m²"), minus(0.5))),
        run(json!({"kind": "divide", "left": number(1.0), "right": quantity(2.0, "m")}))
    );
    assert_eq!(
        run(power(number(-2.0), number(3.0))),
        Ok(Value::number(-8.0))
    );
    for (kind, operand, value) in [("exp", 0.0, 1.0), ("ln", 1.0, 0.0), ("log10", 1000.0, 3.0)] {
        assert_eq!(
            run(json!({"kind": kind, "operand": number(operand)})),
            Ok(Value::number(value))
        );
        assert_eq!(
            run(json!({"kind": kind, "operand": {"kind": "null"}})),
            Ok(Value::Null)
        );
    }
    assert_eq!(
        run(power(parameter("unknown"), json!({"kind": "null"}))),
        Ok(Value::Null)
    );

    // Each cause has its own reason.
    for (value, reason) in [
        (
            json!({"kind": "ln", "operand": number(0.0)}),
            Reason::LogarithmNotPositive,
        ),
        (
            json!({"kind": "log10", "operand": number(-1.0)}),
            Reason::LogarithmNotPositive,
        ),
        (power(number(-1.0), number(0.5)), Reason::NegativeBase),
        (power(number(0.0), number(-2.0)), Reason::ZeroDivisor),
        (
            json!({"kind": "exp", "operand": number(1000.0)}),
            Reason::Overflow,
        ),
    ] {
        assert_eq!(run(value).unwrap_err().reason, reason);
    }

    // The type checker's units, and what it refuses.
    let typed = |value: serde_json::Value| check(&expression(value), "requirement", &Environment);
    assert_eq!(
        typed(power(property("Height"), number(2.0))),
        Ok(Type::Number(Unit::of(Some(QuantityDimension::Area))))
    );
    assert_eq!(
        typed(power(number(2.0), property("Load"))),
        Ok(Type::NUMBER)
    );
    assert_eq!(typed(power(property("Load"), number(2.0))), Ok(Type::Any));
    for (value, path, kind, words) in [
        (
            power(property("Height"), number(0.5)),
            "requirement",
            "Undefined",
            "no whole unit exponents",
        ),
        // The double nearest a third leaves no whole exponent of m³.
        (
            power(quantity(8.0, "m³"), number(1.0 / 3.0)),
            "requirement",
            "Undefined",
            "no whole unit exponents",
        ),
        (
            power(property("Height"), number(200.0)),
            "requirement",
            "Undefined",
            "no whole unit exponents",
        ),
        (
            power(property("Height"), property("Load")),
            "requirement",
            "Undefined",
            "constant exponent",
        ),
        (
            power(quantity(50.0, "dB"), number(2.0)),
            "requirement",
            "Undefined",
            "logarithmic",
        ),
        (
            power(quantity(20.0, "°C"), number(2.0)),
            "requirement",
            "Undefined",
            "°C",
        ),
        (
            power(number(2.0), property("Height")),
            "requirement.power.exponent",
            "Expected",
            "a quantity in m",
        ),
        (
            json!({"kind": "exp", "operand": property("Height")}),
            "requirement.exp.operand",
            "Expected",
            "a quantity in m",
        ),
        (
            json!({"kind": "ln", "operand": quantity(50.0, "dB")}),
            "requirement.ln.operand",
            "Expected",
            "dB",
        ),
        (
            json!({"kind": "log10", "operand": property("Class")}),
            "requirement.log10.operand",
            "NotNumeric",
            "text",
        ),
    ] {
        let (found_path, found) = type_error(value.clone());
        assert_eq!(found_path, path, "{value}");
        assert!(format!("{found:?}").starts_with(kind), "{value}: {found:?}");
        assert!(found.to_string().contains(words), "{value}: {found}");
    }

    // Units known only when read are refused when read.
    let mut context = Context::default();
    context.properties.insert("Load".into(), measured(1.0, 1.0));
    context.parameters.insert("a".into(), Value::number(2.0));
    for value in [
        power(property("Load"), number(0.5)),
        power(property("Load"), parameter("a")),
        power(number(2.0), property("Load")),
        json!({"kind": "ln", "operand": property("Load")}),
    ] {
        let why = evaluate(&expression(value), "v", &mut context)
            .outcome
            .unwrap_err();
        assert!(matches!(why.reason, Reason::Mismatch(_)), "{why}");
    }

    // The text form.
    for (text, tree) in [
        (
            "power(area, -2)",
            json!({"kind": "power", "base": parameter("area"),
            "exponent": {"kind": "negate", "operand": number(2.0)}}),
        ),
        (
            "exp(ln(a) + log10(a))",
            json!({"kind": "exp", "operand": {"kind": "add",
            "left": {"kind": "ln", "operand": parameter("a")},
            "right": {"kind": "log10", "operand": parameter("a")}}}),
        ),
    ] {
        assert_eq!(parse_text(text), Ok(expression(tree)), "{text}");
    }
    assert!(parse_text("power(a)").unwrap_err().contains("takes 2"));
}

/// The rounding a measured operand carries reaches the result, no wider
/// than it moves it: a value beyond a limit by more never meets it.
#[test]
fn powers_carry_the_rounding_of_measured_values() {
    let number =
        |value: f64| json!({"kind": "literal", "value": {"type": "number", "value": value}});
    let limit = |kind: &str, operand: f64| match kind {
        "square" => operand * operand,
        "exp" => operand.exp(),
        "ln" => operand.ln(),
        _ => operand.log10(),
    };
    for kind in ["square", "exp", "ln", "log10"] {
        let tree = |bound: f64| {
            let operand = parameter("a");
            let left = if kind == "square" {
                json!({"kind": "power", "base": operand, "exponent": number(2.0)})
            } else {
                json!({"kind": kind, "operand": operand})
            };
            expression(
                json!({"kind": "compare", "operator": "greaterThanOrEquals", "left": left, "right": number(bound)}),
            )
        };
        let run = |bound: f64, rounding: f64| {
            let mut context = Context::default();
            context.parameters.insert(
                "a".into(),
                Value::Number {
                    value: Interval::point(2.0),
                    unit: Unit::NONE,
                }
                .measured_within(Some(rounding)),
            );
            evaluate(&tree(bound), "v", &mut context).outcome
        };
        // Short of the limit by half its rounding, and by twice it. The
        // rounding stays far below the share of a value that swamps it.
        assert_eq!(
            run(limit(kind, 2.0 + 5e-9), 1e-8),
            Ok(Value::Boolean(true)),
            "{kind}"
        );
        assert_eq!(
            run(limit(kind, 2.0 + 2e-8), 1e-8),
            Ok(Value::Boolean(false)),
            "{kind}"
        );
    }
    // One the rounding takes to zero has no logarithm.
    let mut context = Context::default();
    context
        .parameters
        .insert("a".into(), Value::number(1e-7).measured_within(Some(1e-6)));
    let why = evaluate(
        &expression(json!({"kind": "ln", "operand": parameter("a")})),
        "v",
        &mut context,
    )
    .outcome
    .unwrap_err();
    assert_eq!(why.reason, Reason::LogarithmNotPositive);
}

/// A part of a text and the number a text states: what is read, what is
/// `null`, and what is refused.
#[allow(clippy::too_many_lines)] // Tables of cases.
#[test]
fn a_text_gives_its_part_and_its_number() {
    use axioval_engine::expression::parse_text;
    let text =
        |value: &str| json!({"kind": "literal", "value": {"type": "string", "value": value}});
    let run =
        |tree: serde_json::Value| evaluate(&expression(tree), "v", &mut Context::default()).outcome;
    let part = |value: &str, pattern: &str| {
        run(json!({"kind": "extract", "operand": text(value), "pattern": pattern}))
    };
    let is = |value: &str| Ok(Value::Text(value.into()));
    assert_eq!(part("REI 90", r"REI (\d+)"), is("90"));
    assert_eq!(part("F90-A", r"[FT]?(\d+)(?:-[AB]+)?"), is("90"));
    assert_eq!(part("03.117", r"(\d+)\..*"), is("03"));
    assert_eq!(part("Tür (Süd)", r".*\((.*)\)"), is("Süd"));
    assert_eq!(part("x", "x()"), is(""));
    // The whole text matches or none of it, as the `matches` comparison.
    assert_eq!(part("REI 90 M", r"REI (\d+)"), Ok(Value::Null));
    assert_eq!(part("rei 90", r"REI (\d+)"), Ok(Value::Null));
    assert_eq!(part("a", "a|(b)"), Ok(Value::Null));
    assert_eq!(
        run(
            json!({"kind": "extract", "operand": text("rei 90"), "pattern": r"REI (\d+)",
                   "caseSensitive": false})
        ),
        is("90")
    );
    assert_eq!(
        run(json!({"kind": "extract", "operand": {"kind": "null"}, "pattern": "(a)"})),
        Ok(Value::Null)
    );

    let number = |value: &str, separator: &str| {
        run(json!({"kind": "toNumber", "operand": text(value), "decimalSeparator": separator}))
    };
    for (value, separator, expected) in [
        ("90", "point", 90.0),
        (" 0090 ", "point", 90.0),
        ("1.25", "point", 1.25),
        ("0.1", "point", 0.1),
        ("1,25", "comma", 1.25),
        ("-3,5", "comma", -3.5),
        ("−2", "point", -2.0),
        ("+7", "comma", 7.0),
    ] {
        assert_eq!(
            number(value, separator),
            Ok(Value::number(expected)),
            "{value}"
        );
    }
    assert_eq!(
        run(json!({"kind": "toNumber", "operand": {"kind": "null"}})),
        Ok(Value::Null)
    );
    for (value, separator) in [
        ("", "point"),
        ("-", "point"),
        ("1,25", "point"),
        ("1.250", "comma"),
        ("1.250,5", "comma"),
        ("1.", "point"),
        (".5", "point"),
        ("1E3", "point"),
        ("1 000", "point"),
        ("--1", "point"),
        ("90 min", "point"),
        ("inf", "point"),
        ("NaN", "point"),
        ("٣", "point"),
        (&"9".repeat(400), "point"),
    ] {
        let why = number(value, separator).unwrap_err();
        assert_eq!(why.reason, Reason::NoNumber(value.into()));
        assert!(why.to_string().contains(value), "{why}");
    }

    // Refused when the ruleset compiles.
    for (pattern, words) in [
        ("(", "unclosed"),
        (r"REI \d+", "not 0"),
        (r"(\w+) (\d+)", "not 2"),
    ] {
        let (path, kind) =
            type_error(json!({"kind": "extract", "operand": text("a"), "pattern": pattern}));
        assert_eq!(path, "requirement");
        assert!(matches!(kind, TypeErrorKind::InvalidPattern(_)), "{kind:?}");
        assert!(kind.to_string().contains(words), "{kind}");
    }
    for kind in ["extract", "toNumber"] {
        let mut tree = json!({"kind": kind, "operand": {"kind": "literal", "value": {"type": "number", "value": 1.0}}});
        if kind == "extract" {
            tree["pattern"] = json!("(a)");
        }
        let (path, found) = type_error(tree);
        assert_eq!(path, format!("requirement.{kind}.operand"));
        assert!(matches!(found, TypeErrorKind::NotText(_)), "{found:?}");
    }

    // The text form.
    for (written, tree) in [
        (
            r#"toNumber(extract(rating, "REI ([0-9]+)"))"#,
            json!({"kind": "toNumber", "operand": {"kind": "extract",
                "operand": parameter("rating"), "pattern": "REI ([0-9]+)"}}),
        ),
        (
            r#"toNumber(width, ",")"#,
            json!({"kind": "toNumber", "operand": parameter("width"), "decimalSeparator": "comma"}),
        ),
    ] {
        assert_eq!(parse_text(written), Ok(expression(tree)), "{written}");
    }
    assert!(
        parse_text("extract(a, b)")
            .unwrap_err()
            .contains("in quotes")
    );
    assert!(
        parse_text(r#"toNumber(a, ";")"#)
            .unwrap_err()
            .contains("decimal separator")
    );
}

/// Periods between dates where a property test cannot reach: `null`, broken
/// months, date-times and the ends of the calendar.
#[test]
fn dates_are_counted_and_moved_by_the_calendar() {
    use axioval_engine::expression::parse_text;
    let of = |kind: &str, value: serde_json::Value| json!({"kind": "literal", "value": {"type": kind, "value": value}});
    let run =
        |tree: serde_json::Value| evaluate(&expression(tree), "v", &mut Context::default()).outcome;
    let later = |date: serde_json::Value, months: serde_json::Value| {
        run(json!({"kind": "addMonths", "operand": date, "months": months}))
    };
    let day = || of("date", json!("2024-01-31"));
    assert_eq!(
        later(day(), of("integer", json!(1))),
        Ok(Value::Date("2024-02-29".parse().unwrap()))
    );
    assert_eq!(
        later(
            of("dateTime", json!("2024-01-31T10:00:00+01:00")),
            of("number", json!(-2.0))
        ),
        Ok(Value::DateTime(
            "2023-11-30T10:00:00+01:00".parse().unwrap()
        ))
    );
    assert_eq!(
        later(json!({"kind": "null"}), of("integer", json!(1))),
        Ok(Value::Null)
    );
    assert_eq!(later(day(), json!({"kind": "null"})), Ok(Value::Null));
    for (months, words) in [
        (0.5, "whole number of months"),
        (1e300, "whole number of months"),
        (120_000.0, "0000 to 9999"),
    ] {
        let why = later(day(), of("number", json!(months))).unwrap_err();
        assert!(matches!(why.reason, Reason::Mismatch(_)));
        assert!(why.to_string().contains(words), "{why}");
    }
    assert_eq!(
        run(
            json!({"kind": "daysBetween", "from": of("dateTime", json!("2024-03-02T00:00:00Z")),
                   "to": of("dateTime", json!("2024-03-01T00:00:01Z"))})
        ),
        Ok(Value::integer(0))
    );
    assert_eq!(
        parse_text("daysBetween(start, addMonths(end, -1))"),
        Ok(expression(
            json!({"kind": "daysBetween", "from": parameter("start"),
            "to": {"kind": "addMonths", "operand": parameter("end"),
                   "months": {"kind": "negate", "operand": of("number", json!(1.0))}}})
        ))
    );
}
