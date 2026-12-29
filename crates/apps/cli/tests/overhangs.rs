//! `axioval check` of how far roofs, storeys, hoods and bays reach beyond what
//! they stand on or a building line (#651), end to end through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, drawn as picked, in_the_model, member, metres, outcomes};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

fn near(field: &str, at: f64) -> Value {
    json!({"kind": "between", "operand": member(field), "low": metres(at - 1e-4),
           "high": metres(at + 1e-4)})
}

/// The least or greatest `value` of the sides meeting `where`.
fn of_sides(list: &str, function: &str, when: Option<&Value>, value: &Value) -> Value {
    let value = when.map_or_else(
        || value.clone(),
        |when| {
            json!({"kind": "if", "branches": [{"when": when, "then": value}],
                   "else": {"kind": "literal", "value": {"type": "null"}}})
        },
    );
    json!({"kind": "aggregate", "function": function,
           "over": {"kind": "measured", "name": list}, "value": value})
}

fn degrees(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "quantity", "value": value.to_radians(), "unit": "rad"}})
}

/// Eaves shelter the west wall by half a metre; the other sides have none. The
/// drawing's x axis runs 36.87 degrees north of east in the model.
#[test]
fn eaves_shelter_the_side_they_are_on() {
    let mut drawing = Drawing::new();
    let wall = drawing.element("IFCWALL", [[0.0, 10.0], [0.0, 8.0], [0.0, 3.0]]);
    drawing.element("IFCROOF", [[-0.5, 10.0], [0.0, 8.0], [3.0, 3.2]]);
    let list = "overhangs;over=@walls;reference=project_north";
    // Out of the drawing towards minus x: west and 36.87 degrees to the south.
    let facing = 270.0 - 0.6_f64.atan2(0.8).to_degrees();
    let west = json!({"kind": "between", "operand": member("azimuth"),
        "low": degrees(facing - 1.0), "high": degrees(facing + 1.0)});
    let check = |name: &str, when: Option<&Value>, value: &Value, function: &str| {
        let rule = of_sides(list, function, when, value);
        outcomes(
            name,
            &drawing,
            "IfcRoof",
            &rule,
            &[("walls", picked(&[wall]))],
        )
    };
    let deep = compared(&member("least"), "greaterThanOrEquals", &metres(0.5));
    let shelters = json!({"kind": "or", "operands": [{"kind": "not", "operand": west}, deep]});
    assert_eq!(check("eaves", None, &shelters, "all"), held());
    assert_eq!(check("eaves-2", None, &deep, "all"), ["broken"]);
    let [x, y, _] = in_the_model([0.0, 8.0, 0.0]);
    let place = json!({"kind": "or", "operands": [{"kind": "not", "operand": west},
        {"kind": "and", "operands": [near("start_x", x), near("start_y", y),
            near("along", 8.0), near("beyond", 8.0)]}]});
    assert_eq!(check("eaves-3", None, &place, "all"), held());
}

/// The top storey stays 1.5 m behind the one below, on every side.
#[test]
fn a_top_storey_steps_back() {
    let check = |name: &str, back: f64| {
        let mut drawing = Drawing::new();
        let below = drawing.element("IFCSLAB", [[0.0, 12.0], [0.0, 9.0], [0.0, 0.3]]);
        let above = [[1.5, 10.5], [back, 7.5], [3.0, 3.3]];
        drawing.element("IFCROOF", above);
        let rule = drawn::over(
            "overhangs;over=@below",
            "all",
            &compared(&member("greatest"), "lessThanOrEquals", &metres(-1.5)),
        );
        outcomes(
            name,
            &drawing,
            "IfcRoof",
            &rule,
            &[("below", picked(&[below]))],
        )
    };
    assert_eq!(check("back", 1.5), held());
    assert_eq!(check("back-2", 1.4), ["broken"]);
}

/// A bay may cross the building line by 1.5 m over a third of its length.
#[test]
fn a_bay_crosses_the_building_line_a_little() {
    let check = |name: &str, bay: [[f64; 2]; 2]| {
        let mut drawing = Drawing::new();
        let [x, y] = bay;
        drawing.element("IFCSLAB", [x, y, [3.0, 3.3]]);
        let corners: Vec<Value> = [[0.0, 0.0], [12.0, 0.0], [12.0, 9.0], [0.0, 9.0], [0.0, 0.0]]
            .iter()
            .map(|&[x, y]| {
                let [x, y, _] = in_the_model([x, y, 0.0]);
                json!([x, y])
            })
            .collect();
        let zones = json!({"type": "FeatureCollection", "accuracy": 0,
            "crs": {"type": "name", "properties": {"name": "axioval:model"}},
            "features": [{"type": "Feature", "id": "window",
                "properties": {"kind": "building-window"},
                "geometry": {"type": "Polygon", "coordinates": [corners]}}]});
        drawing.with_file(
            "zones.geojson",
            &zones.to_string(),
            &["--zones", "zones.geojson"],
        );
        let rule = drawn::over(
            "overhangs;zone=window",
            "all",
            &json!({"kind": "and", "operands": [
                compared(&member("greatest"), "lessThanOrEquals", &metres(1.5)),
                compared(&member("beyond"), "lessThanOrEquals", &metres(4.0))]}),
        );
        outcomes(name, &drawing, "IfcSlab", &rule, &[])
    };
    assert_eq!(check("bay", [[4.0, 8.0], [-1.5, 3.0]]), held());
    assert_eq!(check("bay-2", [[4.0, 8.0], [-1.6, 3.0]]), ["broken"]);
    assert_eq!(check("bay-3", [[3.9, 8.0], [-1.5, 3.0]]), ["broken"]);
}

/// A hood reaches 20 cm beyond the stoves under it, taken together.
#[test]
fn a_hood_reaches_beyond_the_stoves() {
    let mut drawing = Drawing::new();
    let one = drawing.element("IFCFURNITURE", [[0.0, 0.9], [0.0, 0.7], [0.0, 0.9]]);
    let two = drawing.element("IFCFURNITURE", [[0.9, 1.5], [0.0, 0.7], [0.0, 0.9]]);
    drawing.element("IFCPLATE", [[-0.2, 1.7], [-0.25, 0.9], [2.0, 2.4]]);
    let check = |name: &str, stoves: &[usize], least: f64| {
        let rule = of_sides("overhangs;over=@stoves", "min", None, &member("least"));
        let rule = compared(&rule, "greaterThanOrEquals", &metres(least));
        outcomes(
            name,
            &drawing,
            "IfcPlate",
            &rule,
            &[("stoves", picked(stoves))],
        )
    };
    assert_eq!(check("hood", &[one, two], 0.2), held());
    assert_eq!(check("hood-2", &[one, two], 0.201), ["broken"]);
    assert_eq!(check("hood-3", &[two], 0.21), ["broken"]);
}
