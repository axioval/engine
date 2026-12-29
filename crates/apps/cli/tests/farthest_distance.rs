//! `axioval check` of how deep rooms are from their windows and from how far a
//! sign is read (#639), end to end through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, member, metres, number, outcomes, over};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

fn value(name: &str) -> Value {
    drawn::measured(name)
}

fn window(drawing: &mut Drawing, x: [f64; 2], y: [f64; 2]) {
    let width = (x[1] - x[0]).max(y[1] - y[0]);
    drawing.boxed(
        "IFCWINDOW",
        [x, y, [0.9, 2.1]],
        &format!("$,1.2,{width:?},.WINDOW.,.SINGLE_PANEL.,$"),
    );
}

/// A room 2.5 m high aired from one side is no deeper than 2.5 times its
/// height, whichever way it stands; one aired from both sides may be deeper.
#[test]
fn a_room_is_no_deeper_from_its_windows_than_its_height_allows() {
    let deep = json!({"kind": "multiply", "left": value("clear_height"), "right": number(2.5)});
    let rule = compared(
        &value("farthest_distance;from=IfcWindow"),
        "lessThanOrEquals",
        &deep,
    );
    let room = |depth: f64, both: bool| {
        let mut drawing = Drawing::new();
        drawing.space([0.0, 3.0], [0.0, depth]);
        window(&mut drawing, [0.0, 3.0], [-0.3, 0.0]);
        if both {
            window(&mut drawing, [0.0, 3.0], [depth, depth + 0.3]);
        }
        drawing
    };
    let check = |name: &str, drawing: &Drawing| outcomes(name, drawing, "IfcSpace", &rule, &[]);
    assert_eq!(check("deep", &room(6.25, false)), held());
    assert_eq!(check("deep-2", &room(6.26, false)), ["broken"]);
    assert_eq!(check("deep-3", &room(12.4, true)), held());
}

/// Behind a cupboard the way round counts, and an L-shaped corridor is read
/// round its corner.
#[test]
fn round_what_stands_in_the_way_it_is_farther() {
    let mut drawing = Drawing::new();
    drawing.space([0.0, 6.0], [0.0, 4.0]);
    window(&mut drawing, [0.0, 6.0], [-0.3, 0.0]);
    // Across the room but for 1 m at one side.
    drawing.element("IFCFURNITURE", [[0.0, 5.0], [2.0, 2.2], [0.0, 2.0]]);
    let within = |more: &str, most: f64| {
        let name = format!("farthest_distance;from=IfcWindow{more}");
        compared(&value(&name), "lessThanOrEquals", &metres(most))
    };
    let check = |name: &str, rule: &Value| outcomes(name, &drawing, "IfcSpace", rule, &[]);
    assert_eq!(check("round", &within("", 4.0)), held());
    // 2.2 m up beside it, then across to the far corner, 5 m on and 1.8 m up.
    let way = 2.2 + 5.0_f64.hypot(1.8);
    let round = ";blockers=IfcFurniture";
    assert_eq!(check("round-2", &within(round, way + 0.02)), held());
    assert_eq!(check("round-3", &within(round, way - 0.02)), ["broken"]);
}

/// A sign is as large as the farthest place of its room asks: read at each
/// room, with the sign as the anchor.
#[test]
fn a_sign_is_large_enough_for_the_distance_it_is_read_from() {
    let check = |name: &str, height: f64| {
        let mut drawing = Drawing::new();
        let room = drawing.space([0.0, 12.0], [0.0, 5.0]);
        let sign = drawing.element(
            "IFCBUILDINGELEMENTPROXY",
            [[0.0, 0.02], [2.0, 2.4], [2.0, 2.0 + height]],
        );
        drawing.holds(room, &[sign]);
        // A hundredth of the distance.
        let read = json!({"kind": "aggregate", "function": "max",
            "over": {"kind": "path", "path": ["IfcRelAggregates:backward"]},
            "value": value("farthest_distance;from=@anchor")});
        let asked = json!({"kind": "divide", "left": read, "right": number(100.0)});
        let own = value("extent;axis=z");
        let rule = compared(&own, "greaterThanOrEquals", &asked);
        outcomes(name, &drawing, "IfcBuildingElementProxy", &rule, &[])
    };
    // 11.98 m along and 2.6 m across: 12.26 m.
    assert_eq!(check("sign", 0.123), held());
    assert_eq!(check("sign-2", 0.122), ["broken"]);
}

/// The place is told in the model's coordinates.
#[test]
fn the_farthest_place_is_named() {
    let mut drawing = Drawing::new();
    drawing.space([0.0, 3.0], [0.0, 6.0]);
    window(&mut drawing, [0.0, 0.5], [-0.3, 0.0]);
    let [x, y, _] = drawn::in_the_model([3.0, 6.0, 0.0]);
    let near = |field: &str, at: f64| {
        json!({"kind": "between", "operand": member(field), "low": metres(at - 0.001),
               "high": metres(at + 0.001)})
    };
    let rule = over(
        "farthest_place;from=IfcWindow",
        "all",
        &json!({"kind": "and", "operands": [near("x", x), near("y", y)]}),
    );
    assert_eq!(outcomes("place", &drawing, "IfcSpace", &rule, &[]), held());
}
