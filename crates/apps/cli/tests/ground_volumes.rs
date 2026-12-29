//! `axioval check` of volumes above and below heights and the ground (#645),
//! end to end through the real binary.
#![allow(missing_docs)]

mod drawn;

use std::fmt::Write as _;

use drawn::{Drawing, compared, in_the_model, measured, outcomes};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

fn cubic(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m3"}})
}

fn near(name: &str, value: f64) -> Value {
    json!({"kind": "between", "operand": measured(name), "low": cubic(value - 0.01),
           "high": cubic(value + 0.01)})
}

/// Ground over 40 m by 40 m of the drawing, as a `LandXML` surface: `height` at
/// each corner, by whether it lies at the start of x.
fn ground(name: &str, heights: [f64; 2]) -> String {
    let corners = [[-10.0, -10.0], [30.0, -10.0], [30.0, 30.0], [-10.0, 30.0]];
    let mut points = String::new();
    for (index, [x, y]) in corners.into_iter().enumerate() {
        let z = if x < 0.0 { heights[0] } else { heights[1] };
        let [east, north, up] = in_the_model([x, y, z]);
        let number = index + 1;
        write!(points, "<P id=\"{number}\">{north:?} {east:?} {up:?}</P>").unwrap();
    }
    format!(
        "<?xml version=\"1.0\"?><LandXML xmlns=\"http://www.landxml.org/schema/LandXML-1.2\" \
         version=\"1.2\"><Units><Metric linearUnit=\"meter\"/></Units><Surfaces>\
         <Surface name=\"{name}\"><Definition surfType=\"TIN\"><Pnts>{points}</Pnts>\
         <Faces><F>1 2 3</F><F>1 3 4</F></Faces></Definition></Surface></Surfaces></LandXML>"
    )
}

/// A house 10 m by 6 m from 1 m below to 5 m above the drawing's zero.
fn house() -> Drawing {
    let mut drawing = Drawing::new();
    drawing.element("IFCSLAB", [[0.0, 10.0], [0.0, 6.0], [-1.0, 5.0]]);
    drawing
}

#[test]
fn a_flood_takes_in_what_lies_below_it() {
    let drawing = house();
    let [_, _, zero] = in_the_model([0.0; 3]);
    let to = |height: f64| format!("volume_between;to={:?}", zero + height);
    let check = |name: &str, rule: &Value| outcomes(name, &drawing, "IfcSlab", rule, &[]);
    assert_eq!(check("flood", &near(&to(0.5), 90.0)), held());
    assert_eq!(check("flood-2", &near(&to(9.0), 360.0)), held());
    let band = format!("volume_between;from={:?};to={:?}", zero, zero + 2.0);
    assert_eq!(check("flood-3", &near(&band, 120.0)), held());
}

/// The ground rises from the drawing's zero at x = 0 by a tenth: half a metre up
/// on average, over a metre of cellar.
#[test]
fn a_house_on_a_slope_has_a_volume_on_either_side_of_the_ground() {
    let mut drawing = house();
    drawing.with_file(
        "ground.xml",
        &ground("before", [-1.0, 3.0]),
        &[
            "--terrain",
            "original@0=ground.xml",
            "--terrain-in",
            "model",
        ],
    );
    let both = json!({"kind": "and", "operands": [
        near("volume_below_ground;terrain=original", 90.0),
        near("volume_above_ground;terrain=original", 270.0)]});
    assert_eq!(outcomes("slope", &drawing, "IfcSlab", &both, &[]), held());
    let whole = json!({"kind": "add",
        "left": measured("volume_below_ground;terrain=original"),
        "right": measured("volume_above_ground;terrain=original")});
    let adds = compared(&whole, "greaterThanOrEquals", &cubic(359.99));
    assert_eq!(outcomes("slope-2", &drawing, "IfcSlab", &adds, &[]), held());
}

/// Levelled at half a metre, as much is dug as is filled; at 40 cm more is dug.
#[test]
fn cut_and_fill_balance_where_the_plot_is_levelled_to_its_middle() {
    let check = |name: &str, level: f64, rule: &Value| {
        let mut drawing = house();
        drawing.with_file(
            "before.xml",
            &ground("before", [-1.0, 3.0]),
            &["--terrain", "original@0=before.xml"],
        );
        drawing.with_file(
            "after.xml",
            &ground("after", [level; 2]),
            &["--terrain", "finished@0=after.xml", "--terrain-in", "model"],
        );
        outcomes(name, &drawing, "IfcSlab", rule, &[])
    };
    // A wedge each: 5 m long, half a metre high, 6 m wide.
    let even = json!({"kind": "and", "operands": [
        near("earthwork_volume;side=cut", 7.5), near("earthwork_volume;side=fill", 7.5)]});
    assert_eq!(check("cut", 0.5, &even), held());
    let more = json!({"kind": "and", "operands": [
        near("earthwork_volume;side=cut", 0.5 * 0.6 * 6.0 * 6.0),
        near("earthwork_volume;side=fill", 0.5 * 0.4 * 4.0 * 6.0)]});
    assert_eq!(check("cut-2", 0.4, &more), held());
}
