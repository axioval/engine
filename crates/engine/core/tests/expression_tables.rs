//! Reading table parameters between their rows: `interpolate` and
//! `lookup2`.
#![allow(missing_docs, clippy::float_cmp)]
use std::collections::BTreeMap;

use axioval_engine::expression::{
    ExpressionContext, Interval, Leaf, Reason, Type, TypeEnvironment, TypeErrorKind, Unit, Value,
    check, evaluate,
};
use axioval_ir::QuantityDimension;
use axioval_ir::contract::{Expression, ParameterValue, TableRow};
use serde_json::json;

fn expression(value: serde_json::Value) -> Expression {
    let expression: Expression = serde_json::from_value(value).unwrap();
    expression.validate().unwrap();
    expression
}

/// Table parameters and plain parameters by name.
#[derive(Default)]
struct Context {
    tables: BTreeMap<String, Vec<TableRow>>,
    parameters: BTreeMap<String, Value>,
}

impl ExpressionContext for Context {
    fn property(&mut self, _: Option<&str>, name: &str) -> Leaf {
        Leaf::unreadable(format!("`{name}` is not measured"))
    }

    fn parameter(&mut self, name: &str) -> Leaf {
        self.parameters.get(name).cloned().map_or_else(
            || Leaf::unreadable(format!("`{name}` is unknown")),
            Leaf::stated,
        )
    }

    fn table(&mut self, table: &str, read: &mut dyn FnMut(&[TableRow]) -> Leaf) -> Leaf {
        match self.tables.get(table) {
            Some(rows) => read(rows),
            None => Leaf::unreadable(format!("no table `{table}`")),
        }
    }
}

fn number(value: f64) -> ParameterValue {
    ParameterValue::Number { value }
}

fn metres(value: f64) -> ParameterValue {
    ParameterValue::Quantity {
        value,
        unit: "m".into(),
    }
}

fn row(cells: &[(&str, ParameterValue)]) -> TableRow {
    cells
        .iter()
        .map(|(column, value)| ((*column).to_owned(), value.clone()))
        .collect()
}

/// `key` → `value` rows of plain numbers.
fn pairs(pairs: &[(f64, f64)]) -> Vec<TableRow> {
    pairs
        .iter()
        .map(|&(key, value)| row(&[("key", number(key)), ("value", number(value))]))
        .collect()
}

fn plain(lower: f64, upper: f64) -> Value {
    Value::Number {
        value: Interval::new(lower, upper).unwrap(),
        unit: Unit::NONE,
    }
}

fn interpolate(key: &serde_json::Value, clamp: bool) -> Expression {
    let mut node = json!({"kind": "interpolate", "table": "t", "keyColumn": "key",
        "key": key, "column": "value"});
    if clamp {
        node["clamp"] = json!(true);
    }
    expression(node)
}

fn key() -> serde_json::Value {
    json!({"kind": "parameter", "name": "k"})
}

/// Interpolates `t` at the parameter `k` = `at`.
fn at(rows: Vec<TableRow>, at: Value, clamp: bool) -> Result<Value, (Reason, String)> {
    let mut context = Context::default();
    context.tables.insert("t".into(), rows);
    context.parameters.insert("k".into(), at);
    evaluate(&interpolate(&key(), clamp), "v", &mut context)
        .outcome
        .map_err(|why| (why.reason.clone(), why.to_string()))
}

fn interval(value: &Value) -> Interval {
    match value {
        Value::Number { value, .. } => *value,
        other => panic!("{other:?} is no number"),
    }
}

/// Whether `value` holds `[lower, upper]` and lies within rounding of it.
fn about(value: &Value, lower: f64, upper: f64) -> bool {
    let value = interval(value);
    value.lower <= lower
        && upper <= value.upper
        && lower - value.lower < 1e-12
        && value.upper - upper < 1e-12
}

#[test]
fn a_key_between_two_rows_is_interpolated_linearly() {
    let rows = pairs(&[(2.0, 10.0), (3.0, 20.0)]);
    let value = at(rows.clone(), Value::number(2.4), false).unwrap();
    assert!(about(&value, 14.0, 14.0), "{value}");
    // A key on a row reads its cell exactly.
    assert_eq!(
        at(rows.clone(), Value::number(3.0), false),
        Ok(Value::number(20.0))
    );
    assert_eq!(at(rows, Value::number(2.0), false), Ok(Value::number(10.0)));
}

#[test]
fn an_interval_key_gives_every_value_its_keys_allow() {
    let rows = pairs(&[(2.0, 10.0), (3.0, 20.0)]);
    let value = at(rows, plain(2.4, 2.6), false).unwrap();
    assert!(about(&value, 14.0, 16.0), "{value}");
    // Across a row whose value is a peak, the peak is in the result.
    let peaked = pairs(&[(1.0, 0.0), (2.0, 10.0), (3.0, 0.0)]);
    let value = at(peaked, plain(1.5, 2.5), false).unwrap();
    assert_eq!(interval(&value), Interval::new(5.0, 10.0).unwrap());
}

#[test]
fn a_key_beyond_the_rows_is_not_evaluated_unless_clamping_is_declared() {
    let rows = pairs(&[(2.0, 10.0), (3.0, 20.0)]);
    let (reason, message) = at(rows.clone(), Value::number(3.5), false).unwrap_err();
    assert!(matches!(reason, Reason::Unreadable(_)), "{reason:?}");
    assert!(
        message.contains("`key` 3.5 lies beyond its last row's, 3, in table `t`")
            && message.contains("`clamp`"),
        "{message}"
    );
    let (_, message) = at(rows.clone(), Value::number(1.0), false).unwrap_err();
    assert!(message.contains("before its first row's, 2"), "{message}");
    // A key interval reaching beyond the rows is not evaluated either.
    assert!(at(rows.clone(), plain(2.5, 3.5), false).is_err());
    // Clamping takes the nearest end row's value.
    assert_eq!(
        at(rows.clone(), Value::number(3.5), true),
        Ok(Value::number(20.0))
    );
    assert_eq!(
        at(rows.clone(), Value::number(1.0), true),
        Ok(Value::number(10.0))
    );
    let value = at(rows, plain(2.5, 3.5), true).unwrap();
    assert!(about(&value, 15.0, 20.0), "{value}");
}

#[test]
fn units_are_checked_and_cells_converted_like_other_arithmetic() {
    // A span table in metres, read at a key stated in millimetres.
    let rows = vec![
        row(&[("key", metres(2.0)), ("value", metres(0.02))]),
        row(&[("key", metres(3.0)), ("value", metres(0.03))]),
    ];
    let span = Value::quantity(Interval::point(2.5), QuantityDimension::Length);
    let value = at(rows.clone(), span, false).unwrap();
    assert!(about(&value, 0.025, 0.025), "{value}");
    let Value::Number { unit, .. } = value else {
        unreachable!()
    };
    assert_eq!(unit, Unit::of(Some(QuantityDimension::Length)));
    // A plain number is no span: a mismatch, never a row.
    let (reason, message) = at(rows, Value::number(2.5), false).unwrap_err();
    assert!(matches!(reason, Reason::Mismatch(_)), "{reason:?}");
    assert!(
        message.contains("`key` is read at 1, but row 1 of table `t` states m"),
        "{message}"
    );
}

#[test]
fn null_gaps_and_repeated_keys_are_told_apart() {
    let rows = pairs(&[(2.0, 10.0), (3.0, 20.0)]);
    assert_eq!(at(rows, Value::Null, false), Ok(Value::Null));
    // A bracketing row stating no value names its key.
    let gap = vec![
        row(&[("key", number(2.0)), ("value", number(10.0))]),
        row(&[("key", number(3.0))]),
    ];
    let (reason, message) = at(gap, Value::number(2.5), false).unwrap_err();
    assert!(matches!(reason, Reason::Unreadable(_)));
    assert!(
        message.contains("table `t` states no `value` for `key` = 3"),
        "{message}"
    );
    // Two rows at one key are no single value.
    let repeated = pairs(&[(2.0, 10.0), (2.0, 11.0), (3.0, 20.0)]);
    let (_, message) = at(repeated, Value::number(2.5), false).unwrap_err();
    assert!(
        message.contains("rows 1, 2 of table `t` state the same keys, `key` = 2"),
        "{message}"
    );
    // A row without a key cannot be placed.
    let keyless = vec![
        row(&[("key", number(2.0)), ("value", number(10.0))]),
        row(&[("value", number(20.0))]),
    ];
    let (_, message) = at(keyless, Value::number(2.0), false).unwrap_err();
    assert!(
        message.contains("row 2 of table `t` states no `key`"),
        "{message}"
    );
}

/// `SplitMix64`, so every run tests the same cases.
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
}

#[test]
fn interpolated_intervals_hold_the_value_at_every_key_they_allow() {
    let mut random = Random(0x7AB1E);
    for _ in 0..1000 {
        let mut keys: Vec<f64> = (0..5).map(|_| random.unit() * 10.0).collect();
        keys.sort_by(f64::total_cmp);
        keys.dedup();
        let values: Vec<f64> = keys.iter().map(|_| random.unit() * 100.0 - 50.0).collect();
        let rows = pairs(
            &keys
                .iter()
                .copied()
                .zip(values.iter().copied())
                .collect::<Vec<_>>(),
        );
        let (first, last) = (keys[0], keys[keys.len() - 1]);
        let lower = first + (last - first) * random.unit();
        let upper = lower + (last - lower) * random.unit();
        let value = interval(&at(rows, plain(lower, upper), false).unwrap());
        for _ in 0..8 {
            let point = lower + (upper - lower) * random.unit();
            let segment = keys
                .windows(2)
                .position(|pair| pair[0] <= point && point <= pair[1]);
            let exact = match segment {
                Some(index) => {
                    let (k0, k1) = (keys[index], keys[index + 1]);
                    let (v0, v1) = (values[index], values[index + 1]);
                    v0 + (point - k0) / (k1 - k0) * (v1 - v0)
                }
                None => values[0],
            };
            assert!(
                value.lower - 1e-9 <= exact && exact <= value.upper + 1e-9,
                "{exact} at {point} outside {value:?}"
            );
        }
    }
}

/// The table `t`: `key` a length, `value` a plain number, `class` text.
struct Environment;

impl TypeEnvironment for Environment {
    fn property(&self, _: Option<&str>, name: &str) -> Result<Type, String> {
        Err(format!("no property `{name}`"))
    }

    fn parameter(&self, name: &str) -> Result<Type, String> {
        match name {
            "span" => Ok(Type::Number(Unit::of(Some(QuantityDimension::Length)))),
            "count" => Ok(Type::Integer),
            other => Err(format!("no parameter `{other}`")),
        }
    }

    fn lookup(&self, table: &str, column: &str) -> Result<(BTreeMap<String, Type>, Type), String> {
        if table != "t" {
            return Err(format!("no table `{table}`"));
        }
        let columns: BTreeMap<String, Type> = [
            (
                "key",
                Type::Number(Unit::of(Some(QuantityDimension::Length))),
            ),
            ("value", Type::Integer),
            ("class", Type::Text),
        ]
        .into_iter()
        .map(|(id, kind)| (id.to_owned(), kind))
        .collect();
        let found = columns
            .get(column)
            .cloned()
            .ok_or_else(|| format!("no column `{column}`"))?;
        Ok((columns, found))
    }
}

#[test]
fn interpolation_is_typed_by_its_columns_and_key() {
    let typed = |node: serde_json::Value| check(&expression(node), "v", &Environment);
    let node = |key_column: &str, key: &str, column: &str| {
        json!({"kind": "interpolate", "table": "t", "keyColumn": key_column,
            "key": {"kind": "parameter", "name": key}, "column": column})
    };
    // Whole numbers interpolate to numbers.
    assert_eq!(typed(node("key", "span", "value")), Ok(Type::NUMBER));
    let error = typed(node("key", "count", "value")).unwrap_err();
    assert_eq!(error.path, "v.interpolate.key");
    assert!(matches!(error.kind, TypeErrorKind::UnitMismatch { .. }));
    let error = typed(node("class", "span", "value")).unwrap_err();
    assert!(matches!(error.kind, TypeErrorKind::NotNumeric(Type::Text)));
    let error = typed(node("key", "span", "class")).unwrap_err();
    assert!(matches!(error.kind, TypeErrorKind::NotNumeric(Type::Text)));
    let error = typed(node("width", "span", "value")).unwrap_err();
    assert!(matches!(error.kind, TypeErrorKind::Unknown(_)));
}

/// A synthetic 3 × 3 grid: `row` 1, 2, 3 by `col` 10, 20, 30, each cell
/// `100 × row + col`, so bilinear interpolation is exact; `missing` leaves
/// out the cell at (`row`, `col`).
fn grid(missing: Option<(f64, f64)>) -> Vec<TableRow> {
    let mut rows = Vec::new();
    for row_key in [1.0, 2.0, 3.0] {
        for column_key in [10.0, 20.0, 30.0] {
            if missing == Some((row_key, column_key)) {
                continue;
            }
            rows.push(row(&[
                ("row", number(row_key)),
                ("col", number(column_key)),
                ("value", number(100.0 * row_key + column_key)),
            ]));
        }
    }
    rows
}

/// Reads `grid` at (`row`, `col`), interpolating as the flags say.
fn two_keys(
    rows: Vec<TableRow>,
    (row_key, column_key): (Value, Value),
    (rows_between, columns_between): (bool, bool),
) -> Result<Value, (Reason, String)> {
    let mut context = Context::default();
    context.tables.insert("t".into(), rows);
    context.parameters.insert("r".into(), row_key);
    context.parameters.insert("c".into(), column_key);
    let mut node = json!({"kind": "lookup2", "table": "t",
        "rowKeyColumn": "row", "rowKey": {"kind": "parameter", "name": "r"},
        "columnKeyColumn": "col", "columnKey": {"kind": "parameter", "name": "c"},
        "column": "value"});
    if rows_between {
        node["interpolateRow"] = json!(true);
    }
    if columns_between {
        node["interpolateColumn"] = json!(true);
    }
    evaluate(&expression(node), "v", &mut context)
        .outcome
        .map_err(|why| (why.reason.clone(), why.to_string()))
}

#[test]
fn a_two_key_table_gives_a_cell_or_interpolates_in_one_key_or_both() {
    let point = |row: f64, column: f64| (Value::number(row), Value::number(column));
    // An exact cell, matched or on the grid lines of interpolated keys.
    for flags in [(false, false), (true, false), (false, true), (true, true)] {
        assert_eq!(
            two_keys(grid(None), point(2.0, 20.0), flags),
            Ok(Value::number(220.0)),
            "{flags:?}"
        );
    }
    // Interpolated in one key: between rows 1 and 2, or columns 20 and 30.
    let value = two_keys(grid(None), point(1.5, 20.0), (true, false)).unwrap();
    assert!(about(&value, 170.0, 170.0), "{value}");
    let value = two_keys(grid(None), point(3.0, 25.0), (false, true)).unwrap();
    assert!(about(&value, 325.0, 325.0), "{value}");
    // Interpolated in both keys.
    let value = two_keys(grid(None), point(1.5, 25.0), (true, true)).unwrap();
    assert!(about(&value, 175.0, 175.0), "{value}");
    // Interval keys give every value they allow, across grid lines.
    let value = two_keys(
        grid(None),
        (plain(1.5, 2.5), plain(15.0, 25.0)),
        (true, true),
    )
    .unwrap();
    assert!(about(&value, 165.0, 275.0), "{value}");
    // A key between rows that is matched exactly matches no row.
    let (_, message) = two_keys(grid(None), point(1.5, 20.0), (false, false)).unwrap_err();
    assert!(
        message.contains("table `t` has no row for `row` = 1.5 and `col` = 20"),
        "{message}"
    );
}

#[test]
fn a_missing_cell_is_not_evaluated_naming_its_keys() {
    let rows = || grid(Some((3.0, 30.0)));
    let (reason, message) = two_keys(
        rows(),
        (Value::number(3.0), Value::number(30.0)),
        (false, false),
    )
    .unwrap_err();
    assert!(matches!(reason, Reason::Unreadable(_)), "{reason:?}");
    assert!(
        message.contains("table `t` has no row for `row` = 3 and `col` = 30"),
        "{message}"
    );
    // Interpolating towards it needs it too, and names it the same way.
    let (_, message) = two_keys(
        rows(),
        (Value::number(2.5), Value::number(25.0)),
        (true, true),
    )
    .unwrap_err();
    assert!(
        message.contains("table `t` has no row for `row` = 3 and `col` = 30"),
        "{message}"
    );
    // Cells away from the gap still read.
    let value = two_keys(
        rows(),
        (Value::number(1.5), Value::number(15.0)),
        (true, true),
    )
    .unwrap();
    assert!(about(&value, 165.0, 165.0), "{value}");
}

#[test]
fn two_keys_clamp_null_and_text_keys_behave_as_one_key_does() {
    // Beyond an interpolated key column: not evaluated unless clamped.
    let beyond = (Value::number(2.0), Value::number(40.0));
    let (_, message) = two_keys(grid(None), beyond.clone(), (false, true)).unwrap_err();
    assert!(
        message.contains("`col` 40 lies beyond its last row's, 30"),
        "{message}"
    );
    let mut context = Context::default();
    context.tables.insert("t".into(), grid(None));
    let clamped = expression(json!({"kind": "lookup2", "table": "t",
        "rowKeyColumn": "row", "rowKey": {"kind": "literal", "value": {"type": "number", "value": 2.0}},
        "columnKeyColumn": "col", "columnKey": {"kind": "literal", "value": {"type": "number", "value": 40.0}},
        "column": "value", "interpolateColumn": true, "clamp": true}));
    assert_eq!(
        evaluate(&clamped, "v", &mut context).outcome,
        Ok(Value::number(230.0))
    );
    // `null` either key is `null`.
    assert_eq!(
        two_keys(grid(None), (Value::Null, Value::number(20.0)), (true, true)),
        Ok(Value::Null)
    );
    // A text row key matched exactly beside an interpolated length.
    let rows = vec![
        row(&[
            ("row", text("XC1")),
            ("col", metres(0.1)),
            ("value", metres(0.02)),
        ]),
        row(&[
            ("row", text("XC1")),
            ("col", metres(0.3)),
            ("value", metres(0.03)),
        ]),
        row(&[
            ("row", text("XC4")),
            ("col", metres(0.1)),
            ("value", metres(0.04)),
        ]),
        row(&[
            ("row", text("XC4")),
            ("col", metres(0.3)),
            ("value", metres(0.05)),
        ]),
    ];
    let thickness = Value::quantity(Interval::point(0.2), QuantityDimension::Length);
    let value = two_keys(
        rows.clone(),
        (Value::Text("XC4".into()), thickness.clone()),
        (false, true),
    )
    .unwrap();
    assert!(about(&value, 0.045, 0.045), "{value}");
    let (_, message) =
        two_keys(rows, (Value::Text("XC2".into()), thickness), (false, true)).unwrap_err();
    assert!(
        message.contains("table `t` has no row for `row` = `XC2` and `col` = 0.1 m"),
        "{message}"
    );
}

fn text(value: &str) -> ParameterValue {
    ParameterValue::String {
        value: value.into(),
    }
}

#[test]
fn two_key_lookups_are_typed_by_their_columns_and_keys() {
    let typed = |node: serde_json::Value| check(&expression(node), "v", &Environment);
    let node = |row_key: serde_json::Value, interpolate_row: bool, column: &str| {
        json!({"kind": "lookup2", "table": "t",
            "rowKeyColumn": "class", "rowKey": row_key, "interpolateRow": interpolate_row,
            "columnKeyColumn": "key", "columnKey": {"kind": "parameter", "name": "span"},
            "interpolateColumn": true, "column": column})
    };
    let class = json!({"kind": "literal", "value": {"type": "string", "value": "XC1"}});
    assert_eq!(typed(node(class.clone(), false, "value")), Ok(Type::NUMBER));
    // A text column is never interpolated, and a text key never either.
    let error = typed(node(class.clone(), false, "class")).unwrap_err();
    assert!(matches!(error.kind, TypeErrorKind::NotNumeric(Type::Text)));
    let error = typed(node(class, true, "value")).unwrap_err();
    assert_eq!(error.path, "v.lookup2.rowKey");
    // A key of another type than its column is refused at its path.
    let error = typed(node(
        json!({"kind": "parameter", "name": "count"}),
        false,
        "value",
    ))
    .unwrap_err();
    assert_eq!(error.path, "v.lookup2.rowKey");
    assert!(matches!(error.kind, TypeErrorKind::Expected { .. }));
}

fn degrees(value: f64, unit: &str) -> ParameterValue {
    ParameterValue::Quantity {
        value,
        unit: unit.into(),
    }
}

fn kelvin(value: f64) -> Value {
    Value::from_literal(&axioval_ir::contract::ScalarValue::Quantity {
        value,
        unit: "K".into(),
    })
    .unwrap()
}

/// Cells in degrees Celsius are kelvins, as keys and as values, beside
/// cells in kelvin; a key that is a difference matches none of them.
#[test]
fn table_cells_in_degrees_celsius_read_with_their_offset() {
    let rows = vec![
        row(&[
            ("key", degrees(-10.0, "°C")),
            ("value", degrees(60.0, "degC")),
        ]),
        row(&[
            ("key", degrees(283.15, "K")),
            ("value", degrees(40.0, "°C")),
        ]),
    ];
    assert_eq!(at(rows.clone(), kelvin(263.15), false), Ok(kelvin(333.15)));
    assert_eq!(at(rows.clone(), kelvin(283.15), false), Ok(kelvin(313.15)));
    let half = at(rows.clone(), kelvin(273.15), false).unwrap();
    assert!((interval(&half).lower - 323.15).abs() < 1e-9, "{half}");
    // The key is a difference: 283.15 K less 10 K is one to the engine.
    let mut context = Context::default();
    context.tables.insert("t".into(), rows);
    context.parameters.insert("k".into(), kelvin(283.15));
    let less = json!({"kind": "subtract", "left": key(), "right":
        {"kind": "literal", "value": {"type": "quantity", "value": 10.0, "unit": "K"}}});
    let refused = evaluate(&interpolate(&less, false), "v", &mut context)
        .outcome
        .unwrap_err();
    assert!(
        matches!(&refused.reason, Reason::Mismatch(why) if why.contains("state the limit in `K`")),
        "{refused}"
    );
}

/// A table of levels is looked up as any other; a level is neither
/// interpolated nor interpolated along.
#[test]
fn levels_are_looked_up_and_never_interpolated() {
    let rows = |key: &dyn Fn(f64) -> ParameterValue, value: &dyn Fn(f64) -> ParameterValue| {
        vec![
            row(&[("key", key(1.0)), ("value", value(53.0))]),
            row(&[("key", key(2.0)), ("value", value(48.0))]),
        ]
    };
    let level = |value: f64| degrees(value, "dB");
    let decibels = |value: f64| Value::Number {
        value: Interval::point(value),
        unit: Unit::DECIBEL,
    };
    // On a row its cell is read, between two it would be a mean of levels.
    let limits = rows(&number, &level);
    assert_eq!(
        at(limits.clone(), Value::number(2.0), false),
        Ok(decibels(48.0))
    );
    for (rows, key) in [
        (limits, Value::number(1.5)),
        (rows(&level, &number), decibels(1.5)),
    ] {
        let (reason, _) = at(rows, key, false).unwrap_err();
        assert!(
            matches!(&reason, Reason::Mismatch(why) if why.contains("logarithmic")),
            "{reason:?}"
        );
    }
    // An exact key in decibels matches a cell in decibels alone.
    let mut context = Context::default();
    context.tables.insert("t".into(), rows(&level, &number));
    let lookup = |key: serde_json::Value| {
        expression(json!({"kind": "lookup2", "table": "t",
            "rowKeyColumn": "key", "rowKey": key,
            "columnKeyColumn": "key", "columnKey": key, "column": "value"}))
    };
    let exact = json!({"kind": "literal", "value": {"type": "quantity", "value": 2, "unit": "dB"}});
    assert_eq!(
        evaluate(&lookup(exact), "v", &mut context).outcome.unwrap(),
        Value::number(48.0)
    );
    let plain = json!({"kind": "literal", "value": {"type": "number", "value": 2}});
    assert!(evaluate(&lookup(plain), "v", &mut context).outcome.is_err());
}
