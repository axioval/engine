//! `axioval check` of measured values whose counterparts a rule's selector
//! picks, or that are the checked object itself (#644), end to end through the
//! real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, drawn as picked, measured, metres, number, of_class, outcomes};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

/// Two walls 2 m and 4 m from a column, the farther one 6 m high.
fn yard() -> (Drawing, usize, usize) {
    let mut drawing = Drawing::new();
    drawing.element("IFCCOLUMN", [[0.0, 0.2], [0.0, 0.2], [0.0, 3.0]]);
    let near = drawing.element("IFCWALL", [[2.2, 2.4], [-2.0, 2.0], [0.0, 1.0]]);
    let far = drawing.element("IFCWALL", [[4.2, 4.4], [-2.0, 2.0], [0.0, 6.0]]);
    (drawing, near, far)
}

/// The wall `sure`, and `open` where nothing tells: its load is a word.
fn maybe(drawing: &mut Drawing, sure: usize, open: usize) -> Value {
    drawing.raw(&format!(
        "{{1}}=IFCPROPERTYSINGLEVALUE('Load',$,IFCLABEL('much'),$);\n\
         {{2}}=IFCPROPERTYSET('0000000000000000000pse',$,'Pset_Drawn',$,({{1}}));\n\
         {{0}}=IFCRELDEFINESBYPROPERTIES('0000000000000000000psr',$,$,$,(#{open}),{{2}});"
    ));
    json!({"kind": "anyOf", "operands": [picked(&[sure]), {"kind": "allOf", "operands": [
        picked(&[open]),
        {"kind": "property", "propertySet": "axioval:drawn.set", "property": "axioval:drawn.load",
         "operator": "greaterThan", "value": {"type": "number", "value": 5.0}}]}]})
}

fn check(name: &str, drawing: &Drawing, rule: &Value, to: &Value) -> Vec<String> {
    outcomes(name, drawing, "IfcColumn", rule, &[("others", to.clone())])
}

/// Each neighbour keeps a distance by its own height: the distance to the
/// object checked and the height are read at the same neighbour.
#[test]
fn a_neighbour_keeps_off_by_its_own_height() {
    let (drawing, ..) = yard();
    let off = |times: f64| {
        json!({"kind": "aggregate", "function": "all",
        "over": {"kind": "selector", "selector": of_class("IfcWall")},
        "value": compared(&measured("distance;to=@anchor;projection=horizontal"), "greaterThanOrEquals",
            &json!({"kind": "multiply", "left": measured("extent;axis=z"), "right": number(times)}))})
    };
    let check = |name: &str, times| outcomes(name, &drawing, "IfcColumn", &off(times), &[]);
    // The far one, 4 m off, is 6 m high.
    assert_eq!(check("height", 0.6), held());
    assert_eq!(check("height-2", 0.7), ["broken"]);
}

/// Only what the selector picks counts, and the checked object itself never
/// does.
#[test]
fn the_distance_runs_to_what_a_selector_picks() {
    let (drawing, near, far) = yard();
    let distance = measured("distance;to=@others");
    let exactly = |at: f64| compared(&distance, "greaterThanOrEquals", &metres(at));
    let more = |at: f64| compared(&distance, "greaterThan", &metres(at));
    for (which, at) in [(near, 2.0), (far, 4.0)] {
        let to = picked(&[which]);
        assert_eq!(check("picked", &drawing, &exactly(at - 0.001), &to), held());
        assert_eq!(
            check("picked-2", &drawing, &more(at + 0.001), &to),
            ["broken"]
        );
    }
    let count = compared(
        &measured("count_within;to=@others;radius=5"),
        "equals",
        &number(2.0),
    );
    let all = json!({"kind": "anyOf", "operands": [of_class("IfcWall"), of_class("IfcColumn")]});
    assert_eq!(check("picked-3", &drawing, &count, &all), held());
}

/// A wall nothing tells is among them leaves both answers open between it and
/// the rest, and none beyond.
#[test]
fn what_a_selector_leaves_open_widens_the_value() {
    let (mut drawing, near, far) = yard();
    let others = maybe(&mut drawing, far, near);
    let at_least =
        |value: &str, limit: Value| compared(&measured(value), "greaterThanOrEquals", &limit);
    let distance = |limit: f64| at_least("distance;to=@others", metres(limit));
    assert_eq!(check("open", &drawing, &distance(1.9), &others), held());
    assert_eq!(
        check("open-2", &drawing, &distance(4.1), &others),
        ["broken"]
    );
    let [why] = &check("open-3", &drawing, &distance(3.0), &others)[..] else {
        panic!("one outcome")
    };
    assert!(why.contains("allow both answers"), "{why}");
    let count = |limit: f64| at_least("count_within;to=@others;radius=5", number(limit));
    assert_eq!(check("open-4", &drawing, &count(1.0), &others), held());
    assert_eq!(check("open-5", &drawing, &count(3.0), &others), ["broken"]);
    assert_ne!(check("open-6", &drawing, &count(2.0), &others), held());
}

/// The part of a slab others lie over, some of them only maybe.
#[test]
fn an_area_lies_between_what_is_surely_covered_and_what_may_be() {
    let mut drawing = Drawing::new();
    drawing.element("IFCSLAB", [[0.0, 4.0], [0.0, 1.0], [0.0, 0.2]]);
    let one = drawing.element("IFCWALL", [[0.0, 1.0], [0.0, 1.0], [0.2, 1.0]]);
    let two = drawing.element("IFCWALL", [[2.0, 4.0], [0.0, 1.0], [0.2, 1.0]]);
    let square = |value: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m2"}});
    let others = [("others", maybe(&mut drawing, one, two))];
    let check = |name: &str, value: &str, operator: &str, limit: f64| {
        let rule = compared(&measured(value), operator, &square(limit));
        outcomes(name, &drawing, "IfcSlab", &rule, &others)
    };
    let over = "plan_overlap;with=@others";
    assert_eq!(check("over", over, "greaterThan", 0.99), held());
    assert_eq!(check("over-2", over, "lessThan", 3.01), held());
    assert_eq!(check("over-3", over, "greaterThan", 3.01), ["broken"]);
    assert!(check("over-4", over, "lessThan", 2.0)[0].contains("allow both answers"));
    let bare = "uncovered_area;by=@others";
    assert_eq!(check("bare", bare, "greaterThan", 0.99), held());
    assert_eq!(check("bare-2", bare, "greaterThan", 3.01), ["broken"]);
    assert!(check("bare-3", bare, "lessThan", 2.0)[0].contains("allow both answers"));
}
