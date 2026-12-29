//! `axioval check` of what a room sees through its windows (#654), end to end
//! through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, drawn as picked, measured, member, metres, number, outcomes, over};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

/// A room 4 m wide and 6 m deep, 2.8 m high, with a window 2 m wide from 0.8 to
/// 2.3 m in the outer face of a wall 0.3 m thick; what stands outside.
fn room(outside: &[[[f64; 2]; 3]]) -> (Drawing, usize, Vec<usize>) {
    let mut drawing = Drawing::new();
    drawing.boxed(
        "IFCSPACE",
        [[0.0, 4.0], [0.0, 6.0], [0.0, 2.8]],
        "$,.ELEMENT.,.INTERNAL.,$",
    );
    let window = drawing.element("IFCWINDOW", [[1.0, 3.0], [-0.3, -0.2], [0.8, 2.3]]);
    let outside = outside
        .iter()
        .map(|at| drawing.element("IFCWALL", *at))
        .collect();
    (drawing, window, outside)
}

fn angle(low: f64, high: f64, more: &str) -> Value {
    let rad = |value: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "rad"}});
    json!({"kind": "between", "operand": measured(&format!("view_angle;windows=IfcWindow{more}")),
           "low": rad(low), "high": rad(high)})
}

fn share(low: f64, high: f64) -> Value {
    json!({"kind": "between", "operand": measured("sky_share;windows=IfcWindow;obstacles=@outside"),
           "low": number(low), "high": number(high)})
}

#[test]
fn the_view_is_as_wide_as_seen_from_the_depth_of_the_room() {
    let (mut drawing, _, _) = room(&[]);
    // From the far corner, half a metre off both walls.
    let hand = (2.5_f64 / 5.8).atan() - (0.5_f64 / 5.5).atan();
    let check = |name: &str, drawing: &Drawing, rule: &Value, picks: &[(&str, Value)]| {
        outcomes(name, drawing, "IfcSpace", rule, picks)
    };
    assert_eq!(
        check(
            "view",
            &drawing,
            &angle(hand - 0.001, hand + 0.001, ""),
            &[]
        ),
        held()
    );
    let desk = drawing.element("IFCFURNITURE", [[1.5, 2.5], [5.0, 6.0], [0.0, 0.7]]);
    let hand = 2.0 * (1.0_f64 / 5.8).atan();
    let there = angle(hand - 0.001, hand + 0.001, ";at=@desk");
    assert_eq!(
        check("view-2", &drawing, &there, &[("desk", picked(&[desk]))]),
        held()
    );
    // A second window, across the corner from the first.
    drawing.element("IFCWINDOW", [[-0.2, -0.1], [4.5, 5.5], [0.8, 2.3]]);
    let wider = angle(hand + 0.3, 2.0, ";at=@desk");
    assert_eq!(
        check("view-3", &drawing, &wider, &[("desk", picked(&[desk]))]),
        held()
    );
}

#[test]
fn a_wall_opposite_bounds_the_view_and_the_part_of_the_floor_seeing_the_sky() {
    let (mut drawing, _, walls) = room(&[
        [[-50.0, 54.0], [-10.4, -10.3], [0.0, 6.0]],
        [[-50.0, 54.0], [-5.4, -5.3], [0.0, 6.0]],
    ]);
    let far = [("outside", picked(&walls[..1]))];
    let distance = |low: f64, high: f64| {
        let far = json!({"kind": "between", "operand": member("distance"), "low": metres(low),
                         "high": metres(high)});
        over(
            "window_views;windows=IfcWindow;obstacles=@outside",
            "all",
            &far,
        )
    };
    let check = |name: &str, rule: &Value, picks: &[(&str, Value)]| {
        outcomes(name, &drawing, "IfcSpace", rule, picks)
    };
    assert_eq!(check("reach", &distance(9.999, 10.001), &far), held());
    let hand = (1.45 * 10.3 - 5.15 * 0.3) / 3.7 / 6.0;
    assert_eq!(check("sky", &share(hand - 0.02, hand + 0.02), &far), held());
    let open = drawing.maybe(walls[0], walls[1]);
    let found = outcomes(
        "sky-2",
        &drawing,
        "IfcSpace",
        &share(hand - 0.02, hand + 0.02),
        &[("outside", open.clone())],
    );
    assert!(found.len() == 1 && found[0] != "broken", "{found:?}");
    let near = compared(
        &over(
            "window_views;windows=IfcWindow;obstacles=@outside",
            "min",
            &member("distance"),
        ),
        "greaterThanOrEquals",
        &metres(4.9),
    );
    assert_eq!(
        outcomes("reach-2", &drawing, "IfcSpace", &near, &[("outside", open)]),
        held()
    );
}
