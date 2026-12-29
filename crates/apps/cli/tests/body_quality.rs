//! `axioval check` of whether bodies are closed and in one piece (#660), end
//! to end through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, member, number, outcomes, over, truth};
use serde_json::{Value, json};

/// The corners and faces of a box, wound outwards.
fn block([x, y, z]: [f64; 3], size: f64, from: usize) -> (Vec<[f64; 3]>, Vec<[usize; 3]>) {
    let corners = (0..8)
        .map(|index| {
            let at = |bit: usize| if index & bit == 0 { 0.0 } else { size };
            [x + at(1), y + at(2), z + at(4)]
        })
        .collect();
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ]
    .iter()
    .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
    .map(|face| face.map(|corner| corner + from))
    .collect();
    (corners, faces)
}

fn blocks(places: &[([f64; 3], f64)]) -> (Vec<[f64; 3]>, Vec<[usize; 3]>) {
    let (mut points, mut faces) = (Vec::new(), Vec::new());
    for &(at, size) in places {
        let (corners, sides) = block(at, size, points.len());
        points.extend(corners);
        faces.extend(sides);
    }
    (points, faces)
}

/// What the body made of `points` and `faces` is told to be.
fn is(name: &str, (points, faces): &(Vec<[f64; 3]>, Vec<[usize; 3]>), conditions: &[Value]) {
    let mut drawing = Drawing::new();
    drawing.meshed("IFCBUILDINGELEMENTPROXY", points, faces, "$,$");
    let rule = over(
        "body_quality",
        "all",
        &json!({"kind": "and", "operands": conditions}),
    );
    let found = outcomes(name, &drawing, "IfcBuildingElementProxy", &rule, &[]);
    assert_eq!(found, Vec::<String>::new(), "{name}");
}

fn count(field: &str, value: f64) -> Value {
    compared(&member(field), "equals", &number(value))
}

fn closed(value: bool) -> Value {
    compared(&member("closed"), "equals", &truth(value))
}

const ONE: ([f64; 3], f64) = ([0.0; 3], 1.0);

#[test]
fn a_box_without_its_lid_is_open() {
    let whole = blocks(&[ONE]);
    let sound = [
        closed(true),
        count("open_edges", 0.0),
        count("pieces", 1.0),
        count("crossings", 0.0),
        count("flat_faces", 0.0),
    ];
    is("sound", &whole, &sound);
    let (points, mut faces) = whole;
    faces.drain(2..4);
    let open = [
        closed(false),
        count("open_edges", 4.0),
        count("pieces", 1.0),
    ];
    is("open", &(points, faces), &open);
}

#[test]
fn parts_lying_apart_are_counted_and_those_that_touch_are_one() {
    let told = |name: &str, other: ([f64; 3], f64), pieces: f64| {
        let parts = [
            closed(true),
            count("pieces", pieces),
            count("crossings", 0.0),
        ];
        is(name, &blocks(&[ONE, other]), &parts);
    };
    told("apart", ([1.01, 0.0, 0.0], 1.0), 2.0);
    // Standing on it, off its edges.
    told("on-it", ([0.2, 0.3, 1.0], 0.5), 1.0);
    told("beside", ([1.0, 0.3, 0.2], 0.5), 1.0);
    told("within", ([0.2, 0.3, 0.2], 0.5), 1.0);
}

#[test]
fn faces_that_cross_or_lie_twice_are_found() {
    let crossed = |name: &str, places: &[([f64; 3], f64)], none: bool| {
        let operator = if none { "equals" } else { "greaterThan" };
        let conditions = [compared(&member("crossings"), operator, &number(0.0))];
        is(name, &blocks(places), &conditions);
    };
    crossed("crossing", &[ONE, ([0.5, 0.5, 0.5], 1.0)], false);
    // Through the diagonals of its faces.
    crossed(
        "crossing-2",
        &[ONE, ([0.25, 0.25, 0.5], 0.5), ([0.5, 0.5, 0.75], 1.0)],
        false,
    );
    crossed("twice", &[ONE, ONE], false);
    crossed(
        "touching",
        &[ONE, ([1.0, 1.0, 0.0], 1.0), ([1.0, 0.0, 0.0], 1.0)],
        true,
    );
}
