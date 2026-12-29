//! `axioval check` of what several objects measure as one and of where plans
//! and bodies centre (#647, #652), end to end through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, drawn as picked, measured, member, metres, number, outcomes, over};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

fn square(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m2"}})
}

fn between(what: &Value, at: f64, unit: fn(f64) -> Value) -> Value {
    json!({"kind": "between", "operand": what, "low": unit(at - 1e-4), "high": unit(at + 1e-4)})
}

fn all_of(list: &str, conditions: &[Value]) -> Value {
    over(list, "all", &json!({"kind": "and", "operands": conditions}))
}

/// Four houses in a row, each 9 m long, are 36 m as one; the garden house
/// beside them does not lengthen what a selector picks.
#[test]
fn a_row_of_houses_is_as_long_as_all_of_them() {
    let mut drawing = Drawing::new();
    let row: Vec<usize> = (0..4)
        .map(|index| {
            let x = 9.0 * f64::from(index);
            drawing.element("IFCSLAB", [[x, x + 9.0], [0.0, 11.0], [0.0, 6.0 + x / 9.0]])
        })
        .collect();
    let shed = drawing.element("IFCSLAB", [[50.0, 53.0], [0.0, 3.0], [0.0, 2.0]]);
    let check = |name: &str, picks: &[usize], conditions: &[Value]| {
        let rule = all_of("joined_outline;of=@row", conditions);
        let found = outcomes(name, &drawing, "IfcSlab", &rule, &[("row", picked(picks))]);
        // Told at each of the five slabs.
        assert!(found.len() == 5 || found.is_empty(), "{found:?}");
        found.first().cloned()
    };
    let is = |field: &str, at: f64| between(&member(field), at, metres);
    let row_measures = vec![
        is("length", 36.0),
        is("width", 11.0),
        is("diagonal", 36.0_f64.hypot(11.0)),
        is("perimeter", 94.0),
        is("height", 9.0),
        compared(&member("pieces"), "equals", &number(1.0)),
    ];
    assert_eq!(check("row", &row, &row_measures), None);
    let mut everything = row;
    everything.push(shed);
    let with_shed = vec![
        is("length", 53.0),
        compared(&member("pieces"), "equals", &number(2.0)),
        between(&member("outer_area"), 405.0, square),
    ];
    assert_eq!(check("row-2", &everything, &with_shed), None);
    let short = vec![compared(&member("length"), "lessThan", &metres(50.0))];
    assert_eq!(check("row-3", &everything, &short), Some("broken".into()));
}

/// A house whose place in the row nothing tells leaves the length between
/// the row without it and with it.
#[test]
fn a_house_that_may_belong_widens_the_row() {
    let mut drawing = Drawing::new();
    let one = drawing.element("IFCSLAB", [[0.0, 20.0], [0.0, 11.0], [0.0, 6.0]]);
    let two = drawing.element("IFCSLAB", [[20.0, 30.0], [0.0, 11.0], [0.0, 6.0]]);
    let row = drawing.maybe(one, two);
    let check = |name: &str, field: &str, operator: &str, limit: f64| {
        let rule = all_of(
            "joined_outline;of=@row",
            &[compared(&member(field), operator, &metres(limit))],
        );
        outcomes(name, &drawing, "IfcSlab", &rule, &[("row", row.clone())])
    };
    assert_eq!(check("may", "length", "lessThan", 30.1), held());
    assert_eq!(check("may-2", "length", "greaterThan", 30.1), ["broken"; 2]);
    assert!(check("may-3", "length", "lessThan", 25.0)[0].contains("both answers"));
    assert_eq!(check("may-4", "width", "lessThan", 11.1), held());
}

/// The rooms a storey holds, reached along a relationship.
#[test]
fn what_a_path_reaches_is_measured_together() {
    let mut drawing = Drawing::new();
    let section = drawing.space([0.0, 1.0], [0.0, 1.0]);
    let rooms = [
        drawing.space([0.0, 10.0], [0.0, 4.0]),
        drawing.space([0.0, 4.0], [4.0, 8.0]),
    ];
    drawing.holds(section, &rooms);
    let rule = |list: &str, convex: f64| {
        all_of(
            list,
            &[
                between(&member("outer_area"), 56.0, square),
                between(&member("convex_area"), convex, square),
            ],
        )
    };
    let check = |name: &str, rule: &Value| {
        let only = json!({"kind": "or", "operands": [
            compared(&measured("plan_area"), "greaterThan", &square(1.1)), rule]});
        outcomes(name, &drawing, "IfcSpace", &only, &[])
    };
    let list = "joined_outline;path=IfcRelAggregates:forward";
    assert_eq!(check("path", &rule(list, 68.0)), held());
    assert_eq!(check("path-2", &rule(list, 67.0)), ["broken"]);
}

/// A column off the middle of its footing, whose placement shares its origin,
/// and one on it.
#[test]
fn a_column_off_the_middle_of_its_footing_is_found() {
    let check = |name: &str, off: f64| {
        let mut drawing = Drawing::new();
        drawing.element("IFCFOOTING", [[0.0, 2.0], [0.0, 2.0], [0.0, 0.5]]);
        drawing.element(
            "IFCCOLUMN",
            [[0.8 + off, 1.2 + off], [0.8, 1.2], [0.5, 3.5]],
        );
        let rule = compared(
            &measured("centre_distance;to=IfcFooting"),
            "lessThanOrEquals",
            &metres(0.1),
        );
        outcomes(name, &drawing, "IfcColumn", &rule, &[])
    };
    assert_eq!(check("off", 0.0), held());
    assert_eq!(check("off-2", 0.1), held());
    assert_eq!(check("off-3", 0.11), ["broken"]);
}

/// A body's centre of gravity: that of an L lies between those of its legs by
/// their volumes.
#[test]
fn a_body_centres_where_its_volume_does() {
    let mut drawing = Drawing::new();
    // 4 x 1 x 1 and, standing on its start, 1 x 1 x 2.
    drawing.meshed(
        "IFCBUILDINGELEMENTPROXY",
        &[
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [4.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 0.0, 3.0],
            [0.0, 0.0, 3.0],
            [0.0, 1.0, 0.0],
            [4.0, 1.0, 0.0],
            [4.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 3.0],
            [0.0, 1.0, 3.0],
        ],
        &[
            [0, 1, 2],
            [0, 2, 3],
            [0, 3, 4],
            [0, 4, 5],
            [6, 8, 7],
            [6, 9, 8],
            [6, 10, 9],
            [6, 11, 10],
            [0, 6, 7],
            [0, 7, 1],
            [1, 7, 8],
            [1, 8, 2],
            [2, 8, 9],
            [2, 9, 3],
            [3, 9, 10],
            [3, 10, 4],
            [4, 10, 11],
            [4, 11, 5],
            [5, 11, 6],
            [5, 6, 0],
        ],
        "$,$",
    );
    let gravity = drawn::in_the_model([9.0 / 6.0, 0.5, 1.0]);
    let middle = drawn::in_the_model([2.0, 0.5, 0.0]);
    let centre = |axis: &str, of: &str, at: f64| {
        between(
            &measured(&format!("centroid;axis={axis};of={of}")),
            at,
            metres,
        )
    };
    let rule = json!({"kind": "and", "operands": [
        centre("x", "body", gravity[0]), centre("y", "body", gravity[1]),
        centre("z", "body", gravity[2]), centre("x", "footprint", middle[0]),
        centre("y", "footprint", middle[1])]});
    assert_eq!(
        outcomes("centre", &drawing, "IfcBuildingElementProxy", &rule, &[]),
        held()
    );
    let height = centre("z", "footprint", 0.0);
    let refused = outcomes(
        "centre-2",
        &drawing,
        "IfcBuildingElementProxy",
        &height,
        &[],
    );
    assert!(refused[0].contains("needs `of=body`"), "{refused:?}");
}
