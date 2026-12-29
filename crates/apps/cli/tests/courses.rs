//! `axioval check` of what is spaced along an object's own axis, outline and
//! curve (#636) and of the bends of swept bodies (#657), end to end through the
//! real binary.
#![allow(missing_docs)]

mod drawn;

use std::f64::consts::FRAC_1_SQRT_2;

use drawn::{Drawing, chosen, compared, member, metres, outcomes, over, truth};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

fn absent(name: &str) -> Value {
    json!({"kind": "isUndefined", "operand": member(name)})
}

/// Every gap, and those at the ends where there are ends, at most `most`.
fn spaced(list: &str, most: f64) -> Value {
    let within = |field: &str| {
        chosen(
            &absent(field),
            &truth(true),
            &compared(&member(field), "lessThanOrEquals", &metres(most)),
        )
    };
    let all: Vec<Value> = ["gap", "start_gap", "end_gap"]
        .into_iter()
        .map(within)
        .collect();
    over(list, "all", &json!({"kind": "and", "operands": all}))
}

/// Studs of a wall that stands at an angle to the model's axes, which the
/// drawing does.
#[test]
fn studs_are_spaced_along_their_own_wall() {
    let mut drawing = Drawing::new();
    let wall = drawing.element("IFCWALL", [[0.0, 3.0], [0.0, 0.1], [0.0, 2.5]]);
    let studs: Vec<usize> = [0.0, 0.6, 1.2, 1.85, 2.4, 2.95]
        .iter()
        .map(|&x| drawing.element("IFCMEMBER", [[x, x + 0.05], [0.0, 0.1], [0.0, 2.5]]))
        .collect();
    drawing.holds(wall, &studs);
    for along in ["long", "own_x"] {
        let list = format!(
            "line_spacing;along={along};members=IfcMember;member_path=IfcRelAggregates:forward"
        );
        let check = |name: &str, most: f64| {
            let name = format!("{name}-{along}");
            outcomes(&name, &drawing, "IfcWall", &spaced(&list, most), &[])
        };
        assert_eq!(check("studs", 0.65), held());
        assert_eq!(check("studs-2", 0.64), ["broken"]);
    }
}

/// Bolts of a plate in three rows of two: rows are spaced, not bolts.
#[test]
fn bolts_side_by_side_are_one_row() {
    let mut drawing = Drawing::new();
    let plate = drawing.element("IFCPLATE", [[0.0, 0.3], [0.0, 0.2], [0.0, 0.01]]);
    let bolts: Vec<usize> = [0.05, 0.15, 0.24]
        .iter()
        .flat_map(|&x| [(x, 0.05), (x, 0.15)])
        .map(|(x, y): (f64, f64)| {
            let at = |c: f64| [c - 0.01, c + 0.01];
            drawing.element("IFCMECHANICALFASTENER", [at(x), at(y), [-0.02, 0.03]])
        })
        .collect();
    drawing.holds(plate, &bolts);
    let list = "line_spacing;along=long;members=IfcMechanicalFastener;\
                member_path=IfcRelAggregates:forward";
    let least = |list: &str, least: f64| {
        let wide = compared(&member("gap"), "greaterThanOrEquals", &metres(least));
        over(list, "all", &chosen(&absent("gap"), &truth(true), &wide))
    };
    let check = |name: &str, rule: &Value| outcomes(name, &drawing, "IfcPlate", rule, &[]);
    let rows = format!("{list};together=0.001");
    assert_eq!(check("bolts", &least(&rows, 0.089)), held());
    assert_eq!(check("bolts-2", &least(&rows, 0.091)), ["broken"]);
    // Bolt by bolt, no order of the two at one station is known.
    let found = check("bolts-3", &least(list, 0.089));
    assert!(found.len() == 1 && found[0] != "broken", "{found:?}");
}

/// Down conductors round a building 20 m by 10 m: 60 m of outline.
#[test]
fn conductors_are_spaced_round_the_corners_of_a_building() {
    let building = |more: &[[f64; 2]]| {
        let mut drawing = Drawing::new();
        let slab = drawing.element("IFCSLAB", [[0.0, 20.0], [0.0, 10.0], [0.0, 0.3]]);
        // At two corners, and midway along a long side.
        let conductors: Vec<usize> = [[0.0, 0.0], [20.0, 10.0], [10.0, 10.0]]
            .iter()
            .chain(more)
            .map(|[x, y]| {
                let at = |c: f64| [c - 0.02, c + 0.02];
                drawing.element("IFCMEMBER", [at(*x), at(*y), [0.0, 6.0]])
            })
            .collect();
        drawing.holds(slab, &conductors);
        drawing
    };
    let list = "line_spacing;along=outline;members=IfcMember;\
                member_path=IfcRelAggregates:forward";
    let check = |name: &str, drawing: &Drawing, most: f64| {
        outcomes(name, drawing, "IfcSlab", &spaced(list, most), &[])
    };
    // From (0, 0) round (20, 0) to (20, 10) it is 30 m, whichever way.
    let three = building(&[]);
    assert_eq!(check("round", &three, 30.0), held());
    assert_eq!(check("round-2", &three, 29.9), ["broken"]);
    let four = building(&[[20.0, 0.0]]);
    assert_eq!(check("round-3", &four, 20.0), held());
    assert_eq!(check("round-4", &four, 19.9), ["broken"]);
}

/// A pipe running 4 m along x, round an elbow of 0.5 m and 3 m up along y, and
/// one with a sharp corner in its place.
fn pipe(elbow: bool) -> (Drawing, usize) {
    let mut drawing = Drawing::new();
    let part = 0.5 * FRAC_1_SQRT_2;
    let pipe = if elbow {
        drawing.swept(
            "IFCPIPESEGMENT",
            (
                &[
                    [0.0, 0.0, 1.0],
                    [4.0, 0.0, 1.0],
                    [4.0 + part, 0.5 - part, 1.0],
                    [4.5, 0.5, 1.0],
                    [4.5, 3.5, 1.0],
                ],
                "IFCLINEINDEX((1,2)),IFCARCINDEX((2,3,4)),IFCLINEINDEX((4,5))",
            ),
            0.05,
            "$,$",
        )
    } else {
        drawing.swept(
            "IFCPIPESEGMENT",
            (
                &[[0.0, 0.0, 1.0], [4.5, 0.0, 1.0], [4.5, 3.5, 1.0]],
                "IFCLINEINDEX((1,2,3))",
            ),
            0.05,
            "$,$",
        )
    };
    (drawing, pipe)
}

#[test]
fn supports_are_spaced_along_a_bent_pipe() {
    let (mut drawing, pipe) = pipe(true);
    let supports: Vec<usize> = [[0.5, 0.0], [3.0, 0.0], [4.5, 1.5], [4.5, 3.0]]
        .iter()
        .map(|[x, y]| {
            let at = |c: f64| [c - 0.03, c + 0.03];
            drawing.element("IFCMEMBER", [at(*x), at(*y), [0.95, 1.05]])
        })
        .collect();
    drawing.holds(pipe, &supports);
    let list = "line_spacing;along=axis;members=IfcMember;member_path=IfcRelAggregates:forward";
    let check = |name: &str, list: &str, most: f64| {
        outcomes(name, &drawing, "IfcPipeSegment", &spaced(list, most), &[])
    };
    // 1 m to the elbow, a quarter of a circle, 1 m on: 2.785 m.
    assert_eq!(check("supports", list, 2.79), held());
    assert_eq!(check("supports-2", list, 2.78), ["broken"]);
    // Between their faces 6 cm less.
    let clear = format!("{list};gap=clear");
    assert_eq!(check("supports-3", &clear, 2.73), held());
    assert_eq!(check("supports-4", &clear, 2.72), ["broken"]);
}

#[test]
fn a_bend_is_no_tighter_than_asked_and_a_corner_is_one() {
    let no_tighter = |field: &str, least: f64| {
        over(
            "bends",
            "all",
            &compared(&member(field), "greaterThanOrEquals", &metres(least)),
        )
    };
    let check = |name: &str, elbow: bool, requirement: &Value| {
        outcomes(name, &pipe(elbow).0, "IfcPipeSegment", requirement, &[])
    };
    assert_eq!(check("bend", true, &no_tighter("radius", 0.5)), held());
    assert_eq!(
        check("bend-2", true, &no_tighter("radius", 0.51)),
        ["broken"]
    );
    assert_eq!(
        check("bend-3", true, &no_tighter("inside_radius", 0.45)),
        held()
    );
    assert_eq!(
        check("bend-4", true, &no_tighter("inside_radius", 0.46)),
        ["broken"]
    );
    assert_eq!(check("bend-5", true, &no_tighter("before", 4.0)), held());
    assert_eq!(
        check("bend-6", true, &no_tighter("after", 3.01)),
        ["broken"]
    );
    assert_eq!(
        check("corner", false, &no_tighter("radius", 0.001)),
        ["broken"]
    );
    // A body given by its faces is swept along no line.
    let mut lump = Drawing::new();
    lump.meshed(
        "IFCPIPESEGMENT",
        &[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        &[[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]],
        "$,$",
    );
    let rule = no_tighter("radius", 0.5);
    let found = outcomes("bend-lump", &lump, "IfcPipeSegment", &rule, &[]);
    assert!(found.len() == 1 && found[0] != "broken", "{found:?}");
}

/// The longest stretch of a member inside what `within` names is at least so
/// long.
fn reaches_in(within: &str, field: &str, least: f64) -> Value {
    let deep = compared(&member(field), "greaterThanOrEquals", &metres(least));
    let list = format!("embedded_stretches;in={within}");
    let any = over(
        &list,
        "any",
        &json!({"kind": "and", "operands": [member("inside"), deep]}),
    );
    json!({"kind": "coalesce", "operands": [any, truth(false)]})
}

/// A bar 16 mm thick reaching 0.3 m into a support, straight and with a bend
/// up in it, along its axis.
#[test]
fn a_bar_is_anchored_along_its_axis() {
    let check = |name: &str, hook: bool, least: f64| {
        let mut drawing = Drawing::new();
        drawing.element("IFCCOLUMN", [[0.0, 0.4], [-0.2, 0.2], [0.0, 3.0]]);
        let part = 0.1 * FRAC_1_SQRT_2;
        let points = [
            [2.0, 0.0, 1.0],
            [0.1 + 0.1, 0.0, 1.0],
            [0.2 - part, 0.0, 1.1 - part],
            [0.1, 0.0, 1.1],
            [0.1, 0.0, 1.5],
        ];
        let sweep: (&[[f64; 3]], &str) = if hook {
            (
                &points,
                "IFCLINEINDEX((1,2)),IFCARCINDEX((2,3,4)),IFCLINEINDEX((4,5))",
            )
        } else {
            (&[[2.0, 0.0, 1.0], [0.1, 0.0, 1.0]], "IFCLINEINDEX((1,2))")
        };
        let tail = "$,$,$,$,$,$,$";
        drawing.swept("IFCREINFORCINGBAR", sweep, 0.008, tail);
        let rule = reaches_in("IfcColumn", "length", least);
        outcomes(name, &drawing, "IfcReinforcingBar", &rule, &[])
    };
    assert_eq!(check("bar", false, 0.3), held());
    assert_eq!(check("bar-2", false, 0.31), ["broken"]);
    // 0.2 m straight, a quarter of a circle, 0.4 m up.
    assert_eq!(check("bar-3", true, 0.757), held());
    assert_eq!(check("bar-4", true, 0.758), ["broken"]);
}

/// A pipe square to its own axis but at 60 degrees to the wall: along itself it
/// runs twice as far out of the wall as it reaches away from it.
#[test]
fn a_pipe_through_an_oblique_wall_reaches_out_on_both_sides() {
    let (sin, cos) = 60.0_f64.to_radians().sin_cos();
    let mut drawing = Drawing::new();
    drawing.element("IFCWALL", [[0.0, 0.2], [-5.0, 5.0], [0.0, 3.0]]);
    let at = |along: f64| [0.1 + along * cos, along * sin, 1.0];
    drawing.swept(
        "IFCPIPESEGMENT",
        (&[at(-1.2), at(1.7)], "IFCLINEINDEX((1,2))"),
        0.05,
        "$,$",
    );
    // The wall takes 0.4 m of it, 1 m is left before and 1.5 m after.
    let out = |field: &str, least: f64| {
        let far = compared(&member(field), "greaterThanOrEquals", &metres(least));
        over(
            "embedded_stretches;in=IfcWall",
            "all",
            &json!({"kind": "or", "operands": [member("inside"), far]}),
        )
    };
    let check = |name: &str, rule: &Value| outcomes(name, &drawing, "IfcPipeSegment", rule, &[]);
    assert_eq!(check("pipe", &out("length", 0.999)), held());
    assert_eq!(check("pipe-2", &out("length", 1.001)), ["broken"]);
    assert_eq!(check("pipe-3", &out("reach", 0.499)), held());
    assert_eq!(check("pipe-4", &out("reach", 0.501)), ["broken"]);
    let through = json!({"kind": "or", "operands": [
        {"kind": "not", "operand": member("inside")},
        {"kind": "not", "operand": {"kind": "or", "operands": [member("first"), member("last")]}}]});
    let through = over("embedded_stretches;in=IfcWall", "all", &through);
    assert_eq!(check("pipe-5", &through), held());
}

/// A square pile through soft ground into the bearing layer, and a beam's own
/// axis through the middle of its section.
#[test]
fn a_pile_of_any_section_is_measured_in_each_layer() {
    let mut drawing = Drawing::new();
    drawing.element("IFCSLAB", [[-3.0, 3.0], [-3.0, 3.0], [-4.0, 0.0]]);
    drawing.element(
        "IFCGEOGRAPHICELEMENT",
        [[-3.0, 3.0], [-3.0, 3.0], [-9.0, -4.0]],
    );
    drawing.boxed("IFCPILE", [[0.0, 0.4], [0.0, 0.4], [-6.5, 0.2]], "$,$,$");
    let check = |name: &str, layer: &str, least: f64| {
        let rule = reaches_in(layer, "length", least);
        outcomes(name, &drawing, "IfcPile", &rule, &[])
    };
    assert_eq!(check("pile", "IfcGeographicElement", 2.5), held());
    assert_eq!(check("pile-2", "IfcGeographicElement", 2.51), ["broken"]);
    assert_eq!(check("pile-3", "IfcSlab", 4.0), held());
    // An object it does not meet has no stretches.
    assert_eq!(check("pile-4", "IfcWall", 0.1), ["broken"]);
}
