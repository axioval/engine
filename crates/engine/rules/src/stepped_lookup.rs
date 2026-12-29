//! Reading a table whose numeric key columns state steps: up to 7 m this
//! limit, up to 13 m that one.
//!
//! A row applies where its other keys match, as in a plain lookup, and
//! every stepped key lies on the row's side of the cell. Of the rows that
//! apply, those most specific in the other keys count, and of these the one
//! nearest in every stepped column. A blank cell is the open end, the
//! farthest step.
//!
//! A key known only within an interval may reach across a step. The row
//! chosen changes only at the numbers in the cells, so the keys tried are
//! the interval's ends, the cells within it and one key between each two of
//! these. The result is the value they agree on, or the hull of the numbers
//! they state: it holds the value at every key the interval allows.

use std::collections::BTreeMap;

use axioval_engine::comparison::{Order, Tolerance};
use axioval_engine::expression::{Interval, Unit, Value};
use axioval_ir::contract::{KeySide, ScalarValue, TableRow};

use crate::expression_leaves::{result_cell, row_test, tied_rows, undecided_row};
use crate::support::table::RowTest;

/// One stepped key column, as it is read.
struct Stepped {
    step: KeySide,
    /// The number in each row's cell; `None` where it is blank.
    cells: Vec<Option<f64>>,
    /// The keys to try, ascending.
    keys: Vec<f64>,
    /// The rounding a measured key carries: one within it of a step lies on
    /// the step, as in a comparison.
    tolerance: Tolerance,
}

impl Stepped {
    fn new(
        rows: &[TableRow],
        column: &str,
        step: KeySide,
        key: Interval,
        unit: &Unit,
    ) -> Result<Self, String> {
        let mut cells = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let Some(cell) = row.get(column) else {
                cells.push(None);
                continue;
            };
            let number = ScalarValue::try_from(cell.clone())
                .ok()
                .and_then(|cell| Value::from_literal(&cell).ok());
            match number {
                Some(Value::Number { value, unit: own }) if own == *unit && value.is_point() => {
                    cells.push(Some(value.lower));
                }
                _ => {
                    return Err(message!(
                        "row {row} states `{column}` as no number in {unit}, so it is no step",
                        row = index + 1,
                        column,
                        unit
                    ));
                }
            }
        }
        let mut ends: Vec<f64> = cells
            .iter()
            .flatten()
            .copied()
            .filter(|&cell| key.contains(cell))
            .chain([key.lower, key.upper])
            .collect();
        ends.sort_by(f64::total_cmp);
        ends.dedup();
        let mut keys = Vec::with_capacity(ends.len() * 2);
        for (index, &end) in ends.iter().enumerate() {
            if let Some(&before) = index.checked_sub(1).and_then(|before| ends.get(before)) {
                let between = before + (end - before) / 2.0;
                if before < between && between < end {
                    keys.push(between);
                }
            }
            keys.push(end);
        }
        Ok(Self {
            step,
            cells,
            keys,
            tolerance: Tolerance::measured(unit),
        })
    }

    /// Whether `row` applies at `key`.
    fn applies(&self, row: usize, key: f64) -> bool {
        let order = match self.step {
            KeySide::UpTo => Order::LessOrEqual,
            KeySide::Below => Order::Less,
            KeySide::From => Order::GreaterOrEqual,
            KeySide::Above => Order::Greater,
        };
        self.cells[row].is_none_or(|cell| {
            self.tolerance
                .order(key, cell)
                .is_some_and(|ordering| order.holds(ordering))
        })
    }

    /// How far the step of `row` lies among those that apply: the least is
    /// the nearest, and a blank cell the farthest.
    fn rank(&self, row: usize) -> f64 {
        match (self.cells[row], self.step) {
            (None, _) => f64::INFINITY,
            (Some(cell), KeySide::UpTo | KeySide::Below) => cell,
            (Some(cell), KeySide::From | KeySide::Above) => -cell,
        }
    }
}

/// The `column` cell of the row that applies at `keys`, those named in
/// `steps` read by their steps; `null` where no row applies, the row leaves
/// `column` blank or a stepped key is `null`.
pub(crate) fn lookup(
    rows: &[TableRow],
    keys: &BTreeMap<String, Value>,
    steps: &BTreeMap<String, KeySide>,
    column: &str,
) -> Result<Value, String> {
    let mut stepped = Vec::with_capacity(steps.len());
    for (name, step) in steps {
        match keys.get(name) {
            None | Some(Value::Null) => return Ok(Value::Null),
            Some(Value::Number { value, unit }) => {
                stepped.push(Stepped::new(rows, name, *step, *value, unit)?);
            }
            Some(other) => {
                return Err(message!(
                    "`{column}` states steps, which a number is held against, not {kind}",
                    column = name,
                    kind = other.kind()
                ));
            }
        }
    }
    let exact: Vec<(&String, &Value)> = keys
        .iter()
        .filter(|(name, _)| !steps.contains_key(*name))
        .collect();
    let mut problem = None;
    let tests: Vec<RowTest> = rows
        .iter()
        .map(|row| row_test(row, exact.iter().copied(), &mut problem))
        .collect();
    let table = Table {
        rows,
        exact,
        tests,
        stepped,
        problem,
    };

    // Every combination of one key per stepped column, the last fastest.
    let mut at = vec![0; table.stepped.len()];
    let mut result = table.read(&at, column)?;
    loop {
        let Some(turning) = (0..at.len())
            .rev()
            .find(|&index| at[index] + 1 < table.stepped[index].keys.len())
        else {
            return Ok(result);
        };
        at[turning] += 1;
        at[turning + 1..].iter_mut().for_each(|index| *index = 0);
        result = either(result, table.read(&at, column)?, column)?;
    }
}

struct Table<'a> {
    rows: &'a [TableRow],
    /// The keys matched exactly.
    exact: Vec<(&'a String, &'a Value)>,
    /// How each row's cells match them.
    tests: Vec<RowTest>,
    stepped: Vec<Stepped>,
    problem: Option<String>,
}

impl Table<'_> {
    /// The `column` cell at one key per stepped column, by index.
    fn read(&self, at: &[usize], column: &str) -> Result<Value, String> {
        let mut applying: Vec<(usize, u32)> = Vec::new();
        for (row, test) in self.tests.iter().enumerate() {
            let applies = self
                .stepped
                .iter()
                .zip(at)
                .all(|(stepped, &key)| stepped.applies(row, stepped.keys[key]));
            match test {
                RowTest::Match(specificity) if applies => applying.push((row, *specificity)),
                RowTest::Undecided if applies => return Err(undecided_row(self.problem.clone())),
                _ => {}
            }
        }
        let Some(best) = applying.iter().map(|&(_, specificity)| specificity).max() else {
            return Ok(Value::Null);
        };
        let tied: Vec<usize> = applying
            .into_iter()
            .filter(|&(_, specificity)| specificity == best)
            .map(|(row, _)| row)
            .collect();
        // Steps are told apart only among rows stating the same other keys.
        let first = tied[0];
        let alike = tied.iter().all(|&row| {
            self.exact
                .iter()
                .all(|(key, _)| self.rows[row].get(*key) == self.rows[first].get(*key))
        });
        let mut nearest = tied.iter().copied().filter(|&row| {
            tied.iter().all(|&other| {
                self.stepped
                    .iter()
                    .all(|stepped| stepped.rank(row) <= stepped.rank(other))
            })
        });
        match (alike, nearest.next(), nearest.next()) {
            (true, Some(row), None) => result_cell(&self.rows[row], column),
            _ => Err(tied_rows(&tied)),
        }
    }
}

/// What holds both results: the value they share, or the hull of two
/// numbers of one unit.
fn either(one: Value, other: Value, column: &str) -> Result<Value, String> {
    match (one, other) {
        (one, other) if one == other => Ok(one),
        (
            Value::Number { value: one, unit },
            Value::Number {
                value: other,
                unit: own,
            },
        ) if unit == own => Ok(Value::Number {
            value: one.hull(other),
            unit,
        }),
        _ => Err(message!(
            "a key reaches across a step between rows that state different `{column}`",
            column
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A row: class, people, depth and limit; `None` leaves the cell blank.
    type Cells<'a> = (Option<&'a str>, Option<f64>, Option<f64>, serde_json::Value);

    fn rows(rows: &[Cells<'_>]) -> Vec<TableRow> {
        rows.iter()
            .map(|(class, people, depth, limit)| {
                let mut row = serde_json::Map::from_iter([("limit".to_owned(), limit.clone())]);
                if let Some(class) = class {
                    row.insert("class".into(), json!({"type": "string", "value": class}));
                }
                for (name, number) in [("people", people), ("depth", depth)] {
                    if let Some(number) = number {
                        row.insert(name.into(), json!({"type": "number", "value": number}));
                    }
                }
                serde_json::from_value(row.into()).unwrap()
            })
            .collect()
    }

    fn number(lower: f64, upper: f64) -> Value {
        Value::Number {
            value: Interval::new(lower, upper).unwrap(),
            unit: Unit::NONE,
        }
    }

    fn at(value: f64) -> Value {
        number(value, value)
    }

    fn limit(value: f64) -> serde_json::Value {
        json!({"type": "number", "value": value})
    }

    fn read(
        rows: &[TableRow],
        keys: &[(&str, Value)],
        steps: &[(&str, KeySide)],
    ) -> Result<Value, String> {
        lookup(
            rows,
            &keys
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect(),
            &steps
                .iter()
                .map(|(name, step)| ((*name).to_owned(), *step))
                .collect(),
            "limit",
        )
    }

    /// Up to 5, up to 20 and up to 200, in no particular order.
    fn widths(open: bool) -> Vec<TableRow> {
        let mut widths = vec![
            (None, Some(20.0), None, limit(1.0)),
            (None, Some(5.0), None, limit(0.875)),
            (None, Some(200.0), None, limit(1.2)),
        ];
        if open {
            widths.push((None, None, None, limit(2.4)));
        }
        rows(&widths)
    }

    #[test]
    fn the_nearest_row_a_key_lies_within_applies() {
        let people =
            |key: f64, step| read(&widths(false), &[("people", at(key))], &[("people", step)]);
        for (key, step, expected) in [
            // On a step the four differ, between two only by direction.
            (5.0, KeySide::UpTo, Some(0.875)),
            (5.0, KeySide::Below, Some(1.0)),
            (5.0, KeySide::From, Some(0.875)),
            (5.0, KeySide::Above, None),
            (20.0, KeySide::Above, Some(0.875)),
            (6.0, KeySide::UpTo, Some(1.0)),
            (6.0, KeySide::Below, Some(1.0)),
            (6.0, KeySide::From, Some(0.875)),
            (6.0, KeySide::Above, Some(0.875)),
            // Beyond the table no row applies.
            (201.0, KeySide::UpTo, None),
            (200.0, KeySide::Below, None),
            (4.0, KeySide::From, None),
        ] {
            assert_eq!(
                people(key, step),
                Ok(expected.map_or(Value::Null, at)),
                "{key} {step:?}"
            );
        }
    }

    #[test]
    fn a_measured_key_within_its_rounding_of_a_step_lies_on_it() {
        let people = |key: f64, unit: Unit, step| {
            let value = Interval::point(key);
            read(
                &widths(false),
                &[("people", Value::Number { value, unit })],
                &[("people", step)],
            )
        };
        let above = 5.0 + 1e-10;
        let measured = || Unit::NONE.within(1e-9);
        assert_eq!(people(above, Unit::NONE, KeySide::UpTo), Ok(at(1.0)));
        assert_eq!(people(above, measured(), KeySide::UpTo), Ok(at(0.875)));
        assert_eq!(people(above, measured(), KeySide::Above), Ok(Value::Null));
        let below = 5.0 - 1e-10;
        assert_eq!(people(below, measured(), KeySide::From), Ok(at(0.875)));
        assert_eq!(people(5.1, measured(), KeySide::UpTo), Ok(at(1.0)));
    }

    #[test]
    fn a_blank_cell_is_the_open_end() {
        let steps = [("people", KeySide::UpTo)];
        let people = |key: f64| read(&widths(true), &[("people", at(key))], &steps);
        assert_eq!(people(200.0), Ok(at(1.2)));
        assert_eq!(people(201.0), Ok(at(2.4)));
        // An open start, under `from`.
        let from = [("people", KeySide::From)];
        assert_eq!(
            read(&widths(true), &[("people", at(3.0))], &from),
            Ok(at(2.4))
        );
        // No key stated is no key within the open end.
        assert_eq!(
            read(&widths(true), &[("people", Value::Null)], &steps),
            Ok(Value::Null)
        );
    }

    #[test]
    fn an_interval_across_a_step_holds_what_both_rows_state() {
        let steps = [("people", KeySide::UpTo)];
        let people = |low, high| read(&widths(false), &[("people", number(low, high))], &steps);
        assert_eq!(people(6.0, 20.0), Ok(at(1.0)));
        // Across one step, and past a whole row.
        assert_eq!(people(19.0, 21.0), Ok(number(1.0, 1.2)));
        assert_eq!(people(4.0, 21.0), Ok(number(0.875, 1.2)));
        // Out of the table: a limit or none, which nothing holds.
        assert!(people(199.0, 201.0).unwrap_err().contains("across a step"));
        // A row strictly within the interval counts though neither end
        // chooses it.
        let peak = rows(&[
            (None, Some(1.0), None, limit(1.0)),
            (None, Some(2.0), None, limit(9.0)),
            (None, Some(3.0), None, limit(1.0)),
        ]);
        let read = read(&peak, &[("people", number(0.5, 2.5))], &steps);
        assert_eq!(read, Ok(number(1.0, 9.0)));
        // Texts agree or are undecided.
        let text = |value: &str| json!({"type": "string", "value": value});
        let ratings = rows(&[
            (None, Some(1.0), None, text("F30")),
            (None, Some(2.0), None, text("F30")),
            (None, Some(3.0), None, text("F90")),
        ]);
        let rating = |low, high| {
            super::lookup(
                &ratings,
                &BTreeMap::from([("people".to_owned(), number(low, high))]),
                &BTreeMap::from([("people".to_owned(), KeySide::UpTo)]),
                "limit",
            )
        };
        assert_eq!(rating(0.5, 2.0), Ok(Value::Text("F30".into())));
        assert!(rating(1.5, 2.5).is_err());
    }

    #[test]
    fn other_keys_choose_the_rows_whose_steps_count() {
        let steps = [("people", KeySide::UpTo)];
        let table = rows(&[
            (Some("A"), Some(10.0), None, limit(1.0)),
            (Some("A"), Some(50.0), None, limit(2.0)),
            (None, Some(20.0), None, limit(3.0)),
            (None, None, None, limit(4.0)),
        ]);
        let read = |class: &str, people: Value| {
            read(
                &table,
                &[("class", Value::Text(class.into())), ("people", people)],
                &steps,
            )
        };
        // The rows of the class win over nearer ones for any class.
        assert_eq!(read("A", at(15.0)), Ok(at(2.0)));
        assert_eq!(read("B", at(15.0)), Ok(at(3.0)));
        // Where none of them applies, the others do.
        assert_eq!(read("A", at(60.0)), Ok(at(4.0)));
    }

    #[test]
    fn two_stepped_columns_take_the_row_nearest_in_both() {
        let steps = [("depth", KeySide::UpTo), ("people", KeySide::UpTo)];
        let grid = [
            (None, Some(1.0), Some(1.0), limit(11.0)),
            (None, Some(1.0), Some(2.0), limit(12.0)),
            (None, Some(2.0), Some(1.0), limit(21.0)),
            (None, Some(2.0), Some(2.0), limit(22.0)),
        ];
        let read = |rows: &[TableRow], people: f64, depth: f64| {
            read(
                rows,
                &[("people", at(people)), ("depth", at(depth))],
                &steps,
            )
        };
        assert_eq!(read(&rows(&grid), 0.5, 0.5), Ok(at(11.0)));
        assert_eq!(read(&rows(&grid), 0.5, 1.5), Ok(at(12.0)));
        assert_eq!(read(&rows(&grid), 1.5, 1.5), Ok(at(22.0)));
        // Without its corner, two rows are each nearer in one column.
        assert!(
            read(&rows(&grid[1..3]), 0.5, 0.5)
                .unwrap_err()
                .contains("tie")
        );
        // Two rows stating the same step tie too.
        assert!(read(&rows(&[grid[0].clone(), grid[0].clone()]), 0.5, 0.5).is_err());
    }

    #[test]
    fn what_is_no_number_of_the_unit_is_refused() {
        let steps = [("class", KeySide::UpTo)];
        let table = rows(&[(Some("A"), None, None, limit(1.0))]);
        assert!(read(&table, &[("class", at(1.0))], &steps).is_err());
        assert!(read(&table, &[("class", Value::Text("A".into()))], &steps).is_err());
    }
}
