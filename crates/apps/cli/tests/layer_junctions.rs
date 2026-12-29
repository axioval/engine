//! `axioval check` of layers running on where elements meet (#640), end to end
//! through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, drawn as picked, member, metres, outcomes, over, truth};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

/// Gives `elements` layers stacking along `axis`, the first at its low end:
/// what each is made of and how thick it is.
fn layered(drawing: &mut Drawing, elements: &[usize], axis: u8, layers: &[(&str, f64)]) {
    let mut lines = String::new();
    let mut names = Vec::new();
    for (index, (material, thickness)) in layers.iter().enumerate() {
        let (one, other) = (10 + 2 * index, 11 + 2 * index);
        lines += &[
            format!("{{{one}}}=IFCMATERIAL('{material}',$,$);\n"),
            format!("{{{other}}}=IFCMATERIALLAYER({{{one}}},{thickness:?},$,$,$,$,$);\n"),
        ]
        .concat();
        names.push(format!("{{{other}}}"));
    }
    let elements: Vec<String> = elements.iter().map(|its| format!("#{its}")).collect();
    drawing.raw(&format!(
        "{lines}{{1}}=IFCMATERIALLAYERSET(({}),'set',$);\n\
         {{2}}=IFCMATERIALLAYERSETUSAGE({{1}},.AXIS{axis}.,.POSITIVE.,0.,$);\n\
         {{0}}=IFCRELASSOCIATESMATERIAL('{:022}',$,$,$,({}),{{2}});",
        names.join(","),
        elements[0].trim_start_matches('#'),
        elements.join(",")
    ));
}

const LIST: &str = "layer_junctions;with=@others;layer=.*wool";

fn every(what: &Value) -> Value {
    over(LIST, "all", what)
}

fn near(field: &str, at: f64) -> Value {
    json!({"kind": "between", "operand": member(field), "low": metres(at - 1e-3),
           "high": metres(at + 1e-3)})
}

/// Two walls 5 m long over one another, a slab between them, its edge under
/// either wool or bare.
fn wall_and_slab(edge: Option<&str>) -> (Drawing, [usize; 3]) {
    let mut drawing = Drawing::new();
    let lower = drawing.element("IFCWALL", [[0.0, 5.0], [0.0, 0.3], [0.0, 3.0]]);
    let upper = drawing.element("IFCWALL", [[0.0, 5.0], [0.0, 0.3], [3.2, 6.0]]);
    layered(
        &mut drawing,
        &[lower, upper],
        2,
        &[("wool", 0.12), ("brick", 0.18)],
    );
    // The slab lies over the whole wall, its first 0.12 m the edge.
    let slab = drawing.element("IFCSLAB", [[0.0, 5.0], [0.0, 4.0], [3.0, 3.2]]);
    layered(
        &mut drawing,
        &[slab],
        2,
        &[(edge.unwrap_or("concrete"), 0.12), ("concrete", 3.88)],
    );
    (drawing, [lower, upper, slab])
}

#[test]
fn insulation_running_on_over_a_slab_edge_is_told_from_one_that_stops() {
    let touches = compared(&member("touches"), "equals", &truth(true));
    let check = |name: &str, edge: Option<&str>, rule: &Value| {
        let (drawing, [_, _, slab]) = wall_and_slab(edge);
        outcomes(
            name,
            &drawing,
            "IfcWall",
            rule,
            &[("others", picked(&[slab]))],
        )
    };
    let whole = json!({"kind": "and", "operands": [
        touches, near("gap", 0.0), near("length", 5.0), near("junction", 5.0)]});
    assert_eq!(check("edge", Some("hard wool"), &every(&whole)), held());
    assert_eq!(check("bare", None, &every(&touches)), ["broken", "broken"]);
}

/// At a corner the wool of the side wall ends at the brick of the front one.
#[test]
fn insulation_stopping_at_a_corner_is_told_by_its_gap() {
    let mut drawing = Drawing::new();
    let front = drawing.element("IFCWALL", [[0.0, 5.0], [0.0, 0.3], [0.0, 3.0]]);
    layered(
        &mut drawing,
        &[front],
        2,
        &[("wool", 0.12), ("brick", 0.18)],
    );
    let side = drawing.element("IFCWALL", [[0.0, 0.3], [0.3, 4.0], [0.0, 3.0]]);
    layered(&mut drawing, &[side], 1, &[("wool", 0.12), ("brick", 0.18)]);
    let others = [("others", picked(&[front, side]))];
    // The wool of the front wall is 0.18 m from the end of the side wall's.
    let gap = every(&near("gap", 0.18));
    assert_eq!(
        outcomes("corner", &drawing, "IfcWall", &gap, &others),
        held()
    );
}

#[test]
fn insulation_runs_up_to_a_window_as_high_as_it_is() {
    let mut drawing = Drawing::new();
    let wall = drawing.element("IFCWALL", [[0.0, 5.0], [0.0, 0.3], [0.0, 3.0]]);
    layered(&mut drawing, &[wall], 2, &[("wool", 0.12), ("brick", 0.18)]);
    let window = drawing.element("IFCWINDOW", [[5.0, 6.0], [0.05, 0.15], [1.0, 2.0]]);
    let joined = over(
        "layer_junctions;with=@others;whole=@others;layer=.*wool",
        "all",
        &json!({"kind": "and", "operands": [near("gap", 0.0), near("length", 1.0)]}),
    );
    let others = [("others", picked(&[window]))];
    assert_eq!(
        outcomes("window", &drawing, "IfcWall", &joined, &others),
        held()
    );
}

#[test]
fn layers_not_as_thick_as_the_wall_stay_open() {
    let mut drawing = Drawing::new();
    let wall = drawing.element("IFCWALL", [[0.0, 5.0], [0.0, 0.3], [0.0, 3.0]]);
    layered(&mut drawing, &[wall], 2, &[("wool", 0.12), ("brick", 0.1)]);
    let slab = drawing.element("IFCSLAB", [[0.0, 5.0], [0.0, 4.0], [3.0, 3.2]]);
    let rule = every(&near("gap", 0.0));
    let found = outcomes(
        "thin",
        &drawing,
        "IfcWall",
        &rule,
        &[("others", picked(&[slab]))],
    );
    assert!(found.len() == 1 && found[0].contains("0.2200"), "{found:?}");
}
