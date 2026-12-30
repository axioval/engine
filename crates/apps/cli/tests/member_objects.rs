//! `axioval check` of what a measured member names (#666), end to end through the
//! real binary: the spaces a door leads to, asked for their uses.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, outcomes, over};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

/// A hall, a corridor behind it and a store behind that, each through a door.
fn rooms() -> (Drawing, [usize; 3]) {
    let mut drawing = Drawing::new();
    let rooms = [[0.0, 4.0], [4.2, 8.0], [8.2, 12.0]].map(|x| drawing.space(x, [0.0, 3.0]));
    for x in [[4.0, 4.2], [8.0, 8.2]] {
        drawing.door(x, [1.0, 2.0]);
    }
    (drawing, rooms)
}

fn named(rooms: &[usize]) -> Value {
    let name = json!({"kind": "property", "propertySet": "axioval:attributes",
                      "property": "axioval:drawn.name"});
    let texts: Vec<Value> = rooms
        .iter()
        .map(|room| json!({"kind": "literal", "value": {"type": "string", "value": room.to_string()}}))
        .collect();
    json!({"kind": "oneOf", "operand": name, "values": texts})
}

/// Every space reached from any holds of `what`.
fn each(field: &str, what: &Value) -> Value {
    over(
        "reached_spaces;through=IfcDoor;spaces=IfcSpace",
        "all",
        &json!({"kind": "aggregate", "function": "all",
                "over": {"kind": "member", "field": field}, "value": what}),
    )
}

#[test]
fn what_a_member_names_is_read_as_any_object() {
    let (drawing, rooms) = rooms();
    let check = |name: &str, rule: &Value| outcomes(name, &drawing, "IfcSpace", rule, &[]);
    assert_eq!(check("all", &each("space", &named(&rooms))), held());
    // The hall and the corridor each reach the store, which is not among them.
    assert_eq!(
        check("some", &each("space", &named(&rooms[..2]))),
        ["broken", "broken"]
    );
    // Measured on the object named, not on the one the rule asks about.
    let floor =
        json!({"kind": "literal", "value": {"type": "quantity", "value": 11.0, "unit": "m2"}});
    let large = compared(&drawn::measured("plan_area"), "greaterThan", &floor);
    assert_eq!(check("large", &each("space", &large)), held());
}

#[test]
#[should_panic(expected = "has no field `doors` that names objects")]
fn a_field_that_names_no_objects_is_refused() {
    let (drawing, rooms) = rooms();
    outcomes(
        "doors",
        &drawing,
        "IfcSpace",
        &each("doors", &named(&rooms)),
        &[],
    );
}

#[test]
#[should_panic(expected = "none is in scope here")]
fn outside_a_measured_list_there_is_no_member() {
    let (drawing, rooms) = rooms();
    let rule = json!({"kind": "aggregate", "function": "all",
                      "over": {"kind": "member", "field": "space"}, "value": named(&rooms)});
    outcomes("alone", &drawing, "IfcSpace", &rule, &[]);
}
