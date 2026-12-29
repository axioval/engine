//! `axioval check` of joints at every place (#649), end to end through the real
//! binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, drawn as picked, member, metres, outcomes};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

/// The least or greatest `field` of the walls' joints.
fn widest(function: &str, field: &str, more: &str) -> Value {
    json!({"kind": "aggregate", "function": function,
        "over": {"kind": "measured", "name": format!("facing_gaps;to=@others;reach=0.1{more}")},
        "value": member(field)})
}

fn between(value: &Value, low: f64, high: f64) -> Value {
    json!({"kind": "between", "operand": value, "low": metres(low), "high": metres(high)})
}

fn check(name: &str, drawing: &Drawing, others: &[usize], rule: &Value) -> Vec<String> {
    outcomes(
        name,
        drawing,
        "IfcWall",
        rule,
        &[("others", picked(others))],
    )
}

/// 10 mm at one end and 60 mm at the other, though never more than 10 mm to the
/// nearest place.
#[test]
fn a_joint_is_as_narrow_as_allowed_at_every_place() {
    let mut drawing = Drawing::new();
    drawing.element("IFCWALL", [[0.0, 3.0], [0.0, 0.2], [0.0, 2.5]]);
    let points = [
        [0.0, 0.21, 0.0],
        [3.0, 0.26, 0.0],
        [3.0, 0.5, 0.0],
        [0.0, 0.5, 0.0],
        [0.0, 0.21, 2.5],
        [3.0, 0.26, 2.5],
        [3.0, 0.5, 2.5],
        [0.0, 0.5, 2.5],
    ];
    let faces = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    let facade = drawing.meshed("IFCPLATE", &points, &faces, "$,$");
    let nearest = json!({"kind": "property", "propertySet": "axioval:measured",
                         "property": "distance;to=@others"});
    let near = compared(&nearest, "lessThanOrEquals", &metres(0.02));
    assert_eq!(check("joint", &drawing, &[facade], &near), held());
    let wide = compared(
        &widest("max", "greatest", ""),
        "lessThanOrEquals",
        &metres(0.02),
    );
    assert_eq!(check("joint-2", &drawing, &[facade], &wide), ["broken"]);
    let ends = json!({"kind": "and", "operands": [
        between(&widest("max", "greatest", ""), 0.0599, 0.0601),
        between(&widest("min", "least", ""), 0.0099, 0.0101)]});
    assert_eq!(check("joint-3", &drawing, &[facade], &ends), held());
    // Wider than 20 mm over 2.4 m of its length.
    let length = between(&widest("max", "length", ";from=0.02"), 2.49, 2.51);
    assert_eq!(check("joint-4", &drawing, &[facade], &length), held());
}

/// A pipe set off the middle of its opening has 10 mm on one side and 50 mm on
/// the other.
#[test]
fn the_ring_round_a_pipe_is_measured_all_round() {
    let mut drawing = Drawing::new();
    drawing.raw(
        "{1}=IFCRECTANGLEHOLLOWPROFILEDEF(.AREA.,$,$,1.,1.,0.42,$,$);\n\
         {2}=IFCEXTRUDEDAREASOLID({1},$,#4,0.2);\n\
         {3}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',({2}));\n\
         {4}=IFCPRODUCTDEFINITIONSHAPE($,$,({3}));\n\
         {0}=IFCWALL('0000000000000000000wal',$,'wall',$,$,#13,{4},$,$);",
    );
    // The opening is 160 mm wide, the pipe 100 mm and 20 mm off its middle.
    let pipe = drawing.element("IFCMEMBER", [[-0.07, 0.03], [-0.05, 0.05], [-1.0, 1.0]]);
    let round = json!({"kind": "and", "operands": [
        between(&widest("max", "greatest", ""), 0.0499, 0.0501),
        between(&widest("min", "least", ""), 0.0099, 0.0101)]});
    assert_eq!(check("ring", &drawing, &[pipe], &round), held());
}
