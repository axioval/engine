//! `axioval check` of what devices cover whose effect lies in a field in front
//! of them (#650), end to end through the real binary.
#![allow(missing_docs)]

mod drawn;

use std::f64::consts::PI;

use drawn::{Drawing, measured, outcomes};
use serde_json::json;

fn held() -> Vec<String> {
    Vec::new()
}

/// A device placed at a point of the drawing, its own x axis turned so many
/// degrees.
fn device(drawing: &mut Drawing, [x, y]: [f64; 2], turned: f64) {
    let own = drawing.raw("");
    let (sin, cos) = turned.to_radians().sin_cos();
    drawing.raw(&format!(
        "{{1}}=IFCCARTESIANPOINT(({x:?},{y:?},2.));\n\
         {{2}}=IFCDIRECTION(({cos:?},{sin:?},0.));\n\
         {{3}}=IFCAXIS2PLACEMENT3D({{1}},#4,{{2}});\n\
         {{4}}=IFCLOCALPLACEMENT(#13,{{3}});\n\
         {{5}}=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,0.05,0.05);\n\
         {{6}}=IFCEXTRUDEDAREASOLID({{5}},$,#4,0.05);\n\
         {{7}}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',({{6}}));\n\
         {{8}}=IFCPRODUCTDEFINITIONSHAPE($,$,({{7}}));\n\
         {{0}}=IFCSENSOR('{own:022}',$,'device',$,$,{{4}},{{8}},$,$);"
    ));
}

/// A room 10 m by 8 m.
fn room() -> Drawing {
    let mut drawing = Drawing::new();
    drawing.space([0.0, 10.0], [0.0, 8.0]);
    drawing
}

/// What of the room's floor is covered lies between the two areas.
fn covers(name: &str, drawing: &Drawing, how: &str, [low, high]: [f64; 2]) -> Vec<String> {
    let square = |value: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m2"}});
    let value = measured(&format!("effective_covered;sources=IfcSensor;{how}"));
    let rule =
        json!({"kind": "between", "operand": value, "low": square(low), "high": square(high)});
    outcomes(name, drawing, "IfcSpace", &rule, &[])
}

#[test]
fn a_device_in_a_corner_covers_its_quarter() {
    let mut drawing = room();
    device(&mut drawing, [0.0, 0.0], 45.0);
    let quarter = 4.0 * PI;
    let how = "mode=disc;range=4;field_axis=own_x;field_angle=";
    let check = |name: &str, more: &str, area: f64| {
        covers(
            name,
            &drawing,
            &format!("{how}{more}"),
            [area - 0.05, area + 0.05],
        )
    };
    assert_eq!(check("corner", "90", quarter), held());
    assert_eq!(check("corner-2", "45", quarter / 2.0), held());
    // Not beneath it.
    assert_eq!(
        check("corner-3", "90;least_range=1", quarter - PI / 4.0),
        held()
    );
    // The other way it faces the walls.
    let back = "mode=disc;range=4;field_axis=minus_x;field_angle=90";
    assert_eq!(covers("corner-4", &drawing, back, [0.0, 0.001]), held());
}

#[test]
fn a_column_hides_what_is_behind_it() {
    let mut drawing = room();
    drawing.element("IFCCOLUMN", [[4.0, 4.5], [3.0, 5.0], [0.0, 2.5]]);
    device(&mut drawing, [1.0, 4.0], 90.0);
    let how = "mode=visible;range=20;blockers=IfcColumn;field_angle=90;field_axis=minus_y";
    // The field reaches the sides 4 m on; behind the column is dark.
    let area = 16.0 + 40.0 - 24.0;
    assert_eq!(
        covers("column", &drawing, how, [area - 0.05, area + 0.05]),
        held()
    );
}

#[test]
fn two_fields_that_overlap_count_once() {
    let mut drawing = room();
    device(&mut drawing, [0.0, 0.0], 45.0);
    device(&mut drawing, [10.0, 0.0], 135.0);
    let how = "mode=disc;range=8;field_angle=90;field_axis=own_x";
    let lens = 128.0 * 0.625_f64.acos() - 5.0 * 156.0_f64.sqrt();
    let area = 32.0 * PI - lens / 2.0;
    assert_eq!(
        covers("two", &drawing, how, [area - 0.4, area + 0.4]),
        held()
    );
}

/// A device whose axis points up faces nobody knows where.
#[test]
fn a_device_facing_nowhere_leaves_the_area_open() {
    let mut drawing = room();
    device(&mut drawing, [5.0, 4.0], 0.0);
    let how = "mode=disc;range=3;field_angle=90;field_axis=own_z";
    assert_eq!(covers("up", &drawing, how, [0.0, 9.1 * PI]), held());
    let [why] = &covers("up-2", &drawing, how, [1.0, 9.1 * PI])[..] else {
        panic!("one outcome")
    };
    assert!(why.contains("both answers"), "{why}");
    let grown = covers(
        "up-3",
        &drawing,
        "range=3;field_angle=90;field_axis=own_x",
        [0.0, 1.0],
    );
    assert!(
        grown[0].contains("need the mode `disc` or `visible`"),
        "{grown:?}"
    );
}
