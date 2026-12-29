//! `axioval check` of what a rolling sphere and a protection angle leave open to
//! lightning (#656), end to end through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{
    Drawing, compared, drawn as picked, in_the_model, member, metres, number, outcomes, over,
};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

/// A building as wide as told and 6 m high, a mast 3 m high in its middle.
fn building(half: f64) -> (Drawing, usize) {
    let mut drawing = Drawing::new();
    drawing.element("IFCSLAB", [[-half, half], [-half, half], [0.0, 6.0]]);
    let mast = drawing.element(
        "IFCBUILDINGELEMENTPROXY",
        [[-0.005, 0.005], [-0.005, 0.005], [6.0, 9.0]],
    );
    (drawing, mast)
}

fn list(more: &str) -> String {
    let [_, _, ground] = in_the_model([0.0; 3]);
    format!("strike_places;terminals=@masts;ground={ground:?};{more}")
}

fn how_many(list: &str, count: f64) -> Value {
    compared(&over(list, "sum", &number(1.0)), "equals", &number(count))
}

#[test]
fn a_mast_keeps_a_small_building_safe_and_not_the_edges_of_a_wider_one() {
    let sphere = list("radius=20");
    let check = |name: &str, half: f64, rule: &Value| {
        let (drawing, mast) = building(half);
        outcomes(
            name,
            &drawing,
            "IfcSlab",
            rule,
            &[("masts", picked(&[mast]))],
        )
    };
    assert_eq!(check("slim", 1.6, &how_many(&sphere, 0.0)), held());
    // The roof is safe to a sphere lying on it, its edges are not.
    assert_eq!(check("wide", 4.5, &how_many(&sphere, 8.0)), held());
    assert_eq!(check("wide-2", 4.5, &how_many(&sphere, 0.0)), ["broken"]);
    let height = json!({"kind": "between", "operand": member("z"), "low": metres(245.999),
                        "high": metres(246.001)});
    assert_eq!(check("wide-3", 4.5, &over(&sphere, "all", &height)), held());
}

#[test]
fn the_protection_angle_leaves_what_lies_outside_the_cone() {
    let area = |more: &str| {
        let roof = json!({"kind": "between", "operand": member("z"), "low": metres(245.999),
                          "high": metres(246.001)});
        let part = drawn::chosen(
            &roof,
            &member("area"),
            &json!({"kind": "literal", "value": {"type": "quantity", "value": 0.0, "unit": "m2"}}),
        );
        over(&list(more), "sum", &part)
    };
    let square = |value: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m2"}});
    let hand = 81.0 - std::f64::consts::PI * 9.0;
    let left = json!({"kind": "between", "operand": area("angle=45"), "low": square(hand - 0.3),
                      "high": square(hand + 0.3)});
    let (drawing, mast) = building(4.5);
    let masts = [("masts", picked(&[mast]))];
    assert_eq!(outcomes("cone", &drawing, "IfcSlab", &left, &masts), held());
    let none = compared(&area("angle=70"), "equals", &square(0.0));
    assert_eq!(
        outcomes("cone-2", &drawing, "IfcSlab", &none, &masts),
        held()
    );
}

#[test]
fn a_mast_that_may_be_one_leaves_it_open() {
    let (mut drawing, mast) = building(1.6);
    let far = drawing.element(
        "IFCBUILDINGELEMENTPROXY",
        [[50.0, 50.1], [50.0, 50.1], [0.0, 1.0]],
    );
    let masts = drawing.maybe(far, mast);
    let safe = how_many(&list("radius=20"), 0.0);
    let found = outcomes("open", &drawing, "IfcSlab", &safe, &[("masts", masts)]);
    assert!(found.len() == 1 && found[0] != "broken", "{found:?}");
}
