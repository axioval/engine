//! `axioval check` of what walls, beams and barriers end at (#655), end to end
//! through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, drawn as picked, member, metres, number, outcomes, over};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

const HIGH: [f64; 2] = [0.0, 3.0];

/// How many ends of the members the rule is read at meet `when`.
fn ends(when: &Value, count: f64) -> Value {
    let one = json!({"kind": "if", "branches": [{"when": when, "then": number(1.0)}],
                     "else": number(0.0)});
    compared(
        &over("member_ends;with=@others", "sum", &one),
        "equals",
        &number(count),
    )
}

fn gap(field: &str, operator: &str, limit: f64) -> Value {
    let stated = json!({"kind": "isDefined", "operand": member(field)});
    json!({"kind": "and", "operands": [stated, compared(&member(field), operator, &metres(limit))]})
}

/// Of a drawing's beams, each held against `rule` with `others` to meet.
fn check(name: &str, drawing: &Drawing, others: &[usize], rule: &Value) -> Vec<String> {
    outcomes(
        name,
        drawing,
        "IfcBeam",
        rule,
        &[("others", picked(others))],
    )
}

fn touches(field: &str) -> Value {
    gap(field, "lessThanOrEquals", 0.0005)
}

/// One end stands free, the other against a wall, or some millimetres short.
#[test]
fn a_free_end_and_a_small_gap_are_told_from_a_joint() {
    let row = |start: f64| {
        let mut drawing = Drawing::new();
        drawing.element("IFCBEAM", [[start, 5.0], [0.0, 0.3], HIGH]);
        let wall = drawing.element("IFCWALL", [[-0.3, 0.0], [-3.0, 3.0], HIGH]);
        (drawing, wall)
    };
    let (joined, wall) = row(0.0);
    assert_eq!(
        check("ends", &joined, &[wall], &ends(&touches("ahead_gap"), 1.0)),
        held()
    );
    assert_eq!(
        check("ends-2", &joined, &[wall], &ends(&member("free"), 1.0)),
        held()
    );
    let (short, wall) = row(0.004);
    let small = json!({"kind": "and", "operands": [
        gap("ahead_gap", "greaterThan", 0.0035), gap("ahead_gap", "lessThan", 0.0045)]});
    assert_eq!(check("ends-3", &short, &[wall], &ends(&small, 1.0)), held());
    // Two walls touching the member's side near one end leave the other free.
    let mut drawing = Drawing::new();
    drawing.element("IFCBEAM", [[0.0, 5.0], [0.0, 0.3], HIGH]);
    let two = [
        drawing.element("IFCWALL", [[0.0, 0.2], [0.3, 3.0], HIGH]),
        drawing.element("IFCWALL", [[0.0, 0.2], [-3.0, 0.0], HIGH]),
    ];
    assert_eq!(
        check("ends-4", &drawing, &two, &ends(&member("free"), 1.0)),
        held()
    );
    assert_eq!(
        check("ends-5", &drawing, &two, &ends(&touches("beside_gap"), 1.0)),
        held()
    );
    assert_eq!(
        check("ends-6", &drawing, &two, &ends(&touches("ahead_gap"), 0.0)),
        held()
    );
}

/// The corners and faces of a body over a convex plan, counter-clockwise.
fn body(outline: &[[f64; 2]], z: [f64; 2]) -> (Vec<[f64; 3]>, Vec<[usize; 3]>) {
    let n = outline.len();
    let points = z
        .iter()
        .flat_map(|&z| outline.iter().map(move |p| [p[0], p[1], z]))
        .collect();
    let mut faces = Vec::new();
    for i in 1..n - 1 {
        faces.push([0, i + 1, i]);
        faces.push([n, n + i, n + i + 1]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        faces.push([i, j, n + j]);
        faces.push([i, n + j, n + i]);
    }
    (points, faces)
}

#[test]
fn a_mitred_corner_and_a_beam_on_a_bracket_are_joints() {
    let mut drawing = Drawing::new();
    let (points, faces) = body(&[[0.0, 0.0], [5.0, 0.0], [4.7, 0.3], [0.0, 0.3]], HIGH);
    drawing.meshed("IFCBEAM", &points, &faces, "$,$");
    let (points, faces) = body(&[[5.0, 0.0], [5.0, 4.0], [4.7, 4.0], [4.7, 0.3]], HIGH);
    let other = drawing.meshed("IFCWALL", &points, &faces, "$,$");
    assert_eq!(
        check(
            "mitre",
            &drawing,
            &[other],
            &ends(&touches("ahead_gap"), 1.0)
        ),
        held()
    );

    let mut drawing = Drawing::new();
    drawing.element("IFCBEAM", [[0.0, 5.0], [0.0, 0.2], [2.6, 3.0]]);
    let bracket = drawing.element("IFCMEMBER", [[0.0, 0.15], [0.0, 0.2], [2.4, 2.6]]);
    let column = drawing.element("IFCCOLUMN", [[-0.32, -0.02], [-0.05, 0.25], HIGH]);
    let both = json!({"kind": "and", "operands": [
        touches("beside_gap"), gap("ahead_gap", "greaterThan", 0.0195)]});
    assert_eq!(
        check("bracket", &drawing, &[bracket, column], &ends(&both, 1.0)),
        held()
    );
}

/// A rail led down into the ground at one end and cut off at the other.
#[test]
fn a_barrier_led_into_the_ground_is_told_from_one_cut_off() {
    let mut drawing = Drawing::new();
    let points = [[0.0, 0.0, 0.7], [10.0, 0.0, 0.7], [14.0, 0.0, -0.1]];
    drawing.swept("IFCBEAM", (&points, "IFCLINEINDEX((1,2,3))"), 0.05, "$,$");
    let ground = drawing.element("IFCSLAB", [[-5.0, 20.0], [-5.0, 5.0], [-1.0, 0.0]]);
    let down = json!({"kind": "and", "operands": [gap("ahead_gap", "lessThanOrEquals", 0.002),
        compared(&member("slope"), "lessThan", &json!({"kind": "literal",
            "value": {"type": "quantity", "value": -0.15, "unit": "rad"}}))]});
    let along = |when: &Value| {
        let rule = ends(when, 1.0).to_string();
        serde_json::from_str(&rule.replace("with=@others", "with=@others;along=axis")).unwrap()
    };
    assert_eq!(check("ground", &drawing, &[ground], &along(&down)), held());
    assert_eq!(
        check("ground-2", &drawing, &[ground], &along(&member("free"))),
        held()
    );
}

/// A square pad has no long axis.
#[test]
fn what_has_no_long_axis_has_no_ends() {
    let mut drawing = Drawing::new();
    drawing.element("IFCSLAB", [[0.0, 1.0], [0.0, 1.0], [0.0, 0.3]]);
    let other = drawing.element("IFCWALL", [[1.0, 1.2], [0.0, 1.0], HIGH]);
    let rule = ends(&member("free"), 1.0);
    let why = outcomes(
        "pad",
        &drawing,
        "IfcSlab",
        &rule,
        &[("others", picked(&[other]))],
    );
    assert!(why[0].contains("no long axis"), "{why:?}");
}
