//! `axioval check` of the water a bund, a floor or a roof holds (#641), end to
//! end through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, drawn as picked, member, metres, outcomes, over};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

fn cubic(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m3"}})
}

fn between(what: &Value, at: f64, unit: fn(f64) -> Value) -> Value {
    json!({"kind": "between", "operand": what, "low": unit(at - 0.001), "high": unit(at + 0.001)})
}

/// All the water the slabs hold, with `more` arguments.
fn holds(more: &str, value: f64) -> Value {
    between(
        &over(
            &format!("water_basins;with=@round{more}"),
            "sum",
            &member("volume"),
        ),
        value,
        cubic,
    )
}

/// A slab 10 m by 6 m with walls 0.2 m thick on its rim, 0.5 m high, and what
/// `front` puts between the two in front, from x = 4 to 5.
fn bund(front: &[[f64; 2]]) -> (Drawing, Vec<usize>) {
    let mut drawing = Drawing::new();
    drawing.element("IFCSLAB", [[0.0, 10.0], [0.0, 6.0], [-0.2, 0.0]]);
    let mut round: Vec<usize> = [
        [[0.0, 10.0], [5.8, 6.0]],
        [[0.0, 0.2], [0.2, 5.8]],
        [[9.8, 10.0], [0.2, 5.8]],
        [[0.0, 4.0], [0.0, 0.2]],
        [[5.0, 10.0], [0.0, 0.2]],
    ]
    .iter()
    .map(|&[x, y]| drawing.element("IFCWALL", [x, y, [0.0, 0.5]]))
    .collect();
    round.extend(
        front
            .iter()
            .map(|&z| drawing.element("IFCWALL", [[4.0, 5.0], [0.0, 0.2], z])),
    );
    (drawing, round)
}

const FLOOR: f64 = 9.6 * 5.6;

#[test]
fn a_bund_holds_as_much_as_its_walls_less_the_tank() {
    let check = |name: &str, (drawing, round): &(Drawing, Vec<usize>), rule: &Value| {
        outcomes(name, drawing, "IfcSlab", rule, &[("round", picked(round))])
    };
    assert_eq!(
        check("bund", &bund(&[[0.0, 0.5]]), &holds("", FLOOR * 0.5)),
        held()
    );
    let (mut drawing, mut round) = bund(&[[0.0, 0.5]]);
    round.push(drawing.element("IFCTANK", [[3.0, 5.0], [2.0, 4.0], [0.0, 3.0]]));
    assert_eq!(
        check("bund-2", &(drawing, round), &holds("", (FLOOR - 4.0) * 0.5)),
        held()
    );
    // A door in the wall, its sill 0.15 m up, and one without.
    let door = bund(&[[0.0, 0.15], [0.4, 0.5]]);
    assert_eq!(check("bund-3", &door, &holds("", FLOOR * 0.15)), held());
    assert_eq!(
        check("bund-4", &bund(&[[0.3, 0.5]]), &holds("", 0.0)),
        held()
    );
}

/// The parapet holds 0.5 m; the emergency overflow lets no more than 0.1 m
/// stand.
#[test]
fn water_stands_no_higher_than_the_overflow() {
    let depth = |at: f64| {
        over(
            "water_basins;with=@round",
            "all",
            &between(&member("depth"), at, metres),
        )
    };
    let (drawing, round) = bund(&[[0.0, 0.1], [0.3, 0.5]]);
    let round = [("round", picked(&round))];
    assert_eq!(
        outcomes("roof", &drawing, "IfcSlab", &depth(0.1), &round),
        held()
    );
    let [_, _, zero] = drawn::in_the_model([0.0; 3]);
    let up_to = holds(&format!(";level={:?}", zero + 0.05), FLOOR * 0.05);
    assert_eq!(
        outcomes("roof-2", &drawing, "IfcSlab", &up_to, &round),
        held()
    );
}
