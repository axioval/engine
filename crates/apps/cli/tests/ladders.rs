//! `axioval check` of ladders modelled as one body or part by part (#648), end
//! to end through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, chosen, compared, member, metres, number, outcomes, over, truth};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

/// Where the parts of a ladder 0.4 m wide between its stiles stand: the first
/// rung at `first`, then ten more 0.28 m apart, the stiles 1.1 m above the last.
fn parts(first: f64) -> Vec<[[f64; 2]; 3]> {
    let last = first + 2.8;
    let mut parts = vec![
        [[-0.02, 0.0], [0.0, 0.06], [0.0, last + 1.1]],
        [[0.4, 0.42], [0.0, 0.06], [0.0, last + 1.1]],
    ];
    parts.extend((0..11).map(|index| {
        let top = f64::from(index).mul_add(0.28, first);
        [[0.0, 0.4], [0.02, 0.05], [top - 0.03, top]]
    }));
    parts
}

/// All of it as one body.
fn as_one(first: f64) -> Drawing {
    let (mut points, mut faces) = (Vec::new(), Vec::new());
    for [x, y, z] in parts(first) {
        let from = points.len();
        points.extend((0..8).map(|index: usize| {
            let at = |bit: usize, [low, high]: [f64; 2]| if index & bit == 0 { low } else { high };
            [at(1, x), at(2, y), at(4, z)]
        }));
        for [a, b, c, d] in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            faces.push([a, b, c].map(|corner: usize| corner + from));
            faces.push([a, c, d].map(|corner: usize| corner + from));
        }
    }
    let mut drawing = Drawing::new();
    drawing.meshed("IFCDISCRETEACCESSORY", &points, &faces, "$,$");
    drawing
}

/// Each part an object of its own, held by the ladder.
fn in_parts(first: f64) -> Drawing {
    let mut drawing = Drawing::new();
    let held: Vec<usize> = parts(first)
        .into_iter()
        .map(|part| drawing.element("IFCMEMBER", part))
        .collect();
    let whole = drawing
        .raw("{0}=IFCDISCRETEACCESSORY('00000000000000000ladder',$,'ladder',$,$,#13,$,$,$);");
    drawing.holds(whole, &held);
    drawing
}

fn all(list: &str, condition: &Value) -> Value {
    over(list, "all", condition)
}

fn within(field: &str, low: f64, high: f64) -> Value {
    json!({"kind": "between", "operand": member(field), "low": metres(low), "high": metres(high)})
}

#[test]
fn rungs_keep_their_spacing_in_one_body_and_in_parts() {
    let ladders = |first: f64| {
        [
            ("one", as_one(first), "ladder_rungs"),
            (
                "parts",
                in_parts(first),
                "ladder_rungs;pieces=IfcRelAggregates:forward",
            ),
        ]
    };
    let check = |name: String, drawing: &Drawing, rule: &Value| {
        outcomes(&name, drawing, "IfcDiscreteAccessory", rule, &[])
    };
    for (name, drawing, list) in &ladders(0.28) {
        let even = json!({"kind": "and", "operands": [within("spacing", 0.2799, 0.2801),
            within("clear_width", 0.3999, 0.4001), within("depth", 0.0299, 0.0301)]});
        assert_eq!(
            check(format!("{name}-even"), drawing, &all(list, &even)),
            held()
        );
        let count = compared(&over(list, "sum", &number(1.0)), "equals", &number(11.0));
        assert_eq!(check(format!("{name}-count"), drawing, &count), held());
        let hold = chosen(
            &member("last"),
            &within("above", 1.0999, 1.1001),
            &truth(true),
        );
        assert_eq!(
            check(format!("{name}-hold"), drawing, &all(list, &hold)),
            held()
        );
    }
    for (name, drawing, list) in &ladders(0.4) {
        let even = all(list, &within("spacing", 0.0, 0.3));
        assert_eq!(check(format!("{name}-first"), drawing, &even), ["broken"]);
    }
}
