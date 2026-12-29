//! `axioval check` of bodies against the ground at every place (#637), end to
//! end through the real binary: once against a terrain supplied as a file, once
//! against the same ground modelled as the site's body.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, in_the_model, member, metres, outcomes, over};
use serde_json::{Value, json};

/// The ground's corners: falling from 0 m at x = 0 to -2 m at x = 20, level on
/// to x = 40, 20 m wide.
const CORNERS: [[f64; 3]; 6] = [
    [0.0, 0.0, 0.0],
    [20.0, 0.0, -2.0],
    [40.0, 0.0, -2.0],
    [0.0, 20.0, 0.0],
    [20.0, 20.0, -2.0],
    [40.0, 20.0, -2.0],
];
const FACES: [[usize; 3]; 4] = [[0, 1, 4], [0, 4, 3], [1, 2, 5], [1, 5, 4]];

/// `draw`, over the ground as a file or as the body of the site.
fn drawn(as_file: bool, draw: &dyn Fn(&mut Drawing)) -> Drawing {
    let mut drawing = Drawing::new();
    draw(&mut drawing);
    if as_file {
        let points: Vec<String> = CORNERS
            .iter()
            .enumerate()
            .map(|(index, corner)| {
                let [x, y, z] = in_the_model(*corner);
                format!("<P id=\"{index}\">{y} {x} {z}</P>\n")
            })
            .collect();
        let faces: Vec<String> = FACES
            .iter()
            .map(|[a, b, c]| format!("<F>{a} {b} {c}</F>\n"))
            .collect();
        let file = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <LandXML xmlns=\"http://www.landxml.org/schema/LandXML-1.2\" version=\"1.2\">\n\
             <Units><Metric linearUnit=\"meter\" areaUnit=\"squareMeter\" \
             volumeUnit=\"cubicMeter\"/></Units>\n\
             <Surfaces><Surface name=\"Ground\"><Definition surfType=\"TIN\">\n\
             <Pnts>\n{}</Pnts>\n<Faces>\n{}</Faces>\n\
             </Definition></Surface></Surfaces>\n</LandXML>\n",
            points.concat(),
            faces.concat()
        );
        drawing.with_file(
            "ground.xml",
            &file,
            &[
                "--terrain",
                "finished@0=ground.xml",
                "--terrain-in",
                "model",
            ],
        );
    } else {
        // A block 5 m deep beneath the same surface.
        let mut points = CORNERS.to_vec();
        points.extend(CORNERS.map(|[x, y, _]| [x, y, -5.0]));
        let mut faces = FACES.to_vec();
        faces.extend(FACES.map(|[a, b, c]| [a + 6, c + 6, b + 6]));
        let round = [0, 1, 2, 5, 4, 3];
        for (index, &from) in round.iter().enumerate() {
            let to = round[(index + 1) % round.len()];
            faces.push([from + 6, to + 6, to]);
            faces.push([from + 6, to, from]);
        }
        drawing.meshed("IFCSITE", &points, &faces, "$,.ELEMENT.,$,$,$,$,$");
    }
    drawing
}

fn all(list: &str, field: &str, operator: &str, limit: f64) -> Value {
    let kept = compared(&member(field), operator, &metres(limit));
    over(
        list,
        "all",
        &json!({"kind": "and", "operands": [kept, member("whole")]}),
    )
}

/// Both grounds give one verdict.
#[track_caller]
fn verdict(name: &str, class: &str, draw: &dyn Fn(&mut Drawing), rule: &Value) -> Vec<String> {
    let [file, body] = [true, false].map(|as_file| {
        let name = format!("{name}-{as_file}");
        outcomes(&name, &drawn(as_file, draw), class, rule, &[])
    });
    assert_eq!(file.len(), body.len(), "{file:?} {body:?}");
    if file.iter().all(|outcome| outcome == "broken") {
        assert_eq!(file, body);
    }
    file
}

/// A level pipe 10 cm thick, its top 1.5 m below the ground's upper end: under
/// falling ground its cover shrinks to nothing, though its mean is a good metre.
#[test]
fn a_pipe_keeps_its_cover_at_every_place() {
    let pipe = |to: f64| {
        move |drawing: &mut Drawing| {
            drawing.element("IFCPIPESEGMENT", [[2.0, to], [9.0, 9.1], [-1.8, -1.7]]);
        }
    };
    let covered = |depth: f64| {
        all(
            "terrain_distances;terrain=finished;edge=top",
            "greatest",
            "lessThanOrEquals",
            -depth,
        )
    };
    let check = |name: &str, to: f64, depth: f64| {
        verdict(name, "IfcPipeSegment", &pipe(to), &covered(depth))
    };
    let held: [String; 0] = [];
    // At x = 7 the ground lies at -0.7 m, one metre above.
    assert_eq!(check("cover", 7.0, 0.99), held);
    assert_eq!(check("cover-2", 7.0, 1.01), ["broken"]);
    assert_eq!(check("cover-3", 12.0, 0.99), ["broken"]);
}

/// The ground a building stands on is not what lies beside it: along its
/// outline its base lies 20 cm to 1.8 m above the ground.
#[test]
fn a_plinth_is_measured_all_round_the_building() {
    let house = |drawing: &mut Drawing| {
        drawing.element("IFCSLAB", [[2.0, 18.0], [4.0, 14.0], [0.0, 0.3]]);
    };
    let list = "terrain_distances;terrain=finished;along=outline";
    let check = |name: &str, field: &str, operator: &str, limit: f64| {
        verdict(name, "IfcSlab", &house, &all(list, field, operator, limit))
    };
    let held: [String; 0] = [];
    assert_eq!(check("plinth", "least", "greaterThanOrEquals", 0.19), held);
    assert_eq!(
        check("plinth-2", "least", "greaterThanOrEquals", 0.21),
        ["broken"]
    );
    assert_eq!(
        check("plinth-3", "greatest", "lessThanOrEquals", 1.81),
        held
    );
    assert_eq!(
        check("plinth-4", "greatest", "lessThanOrEquals", 1.79),
        ["broken"]
    );
}

/// Where the ground ends, the rest is not measured, and the rule says so.
#[test]
fn a_fence_running_beyond_the_ground_is_not_held() {
    let fence = |to: f64| {
        move |drawing: &mut Drawing| {
            drawing.element("IFCRAILING", [[30.0, to], [9.0, 9.1], [-2.0, -0.5]]);
        }
    };
    let low = all(
        "terrain_distances;terrain=finished;edge=top",
        "greatest",
        "lessThanOrEquals",
        1.8,
    );
    let held: [String; 0] = [];
    assert_eq!(verdict("fence", "IfcRailing", &fence(39.0), &low), held);
    assert_eq!(
        verdict("fence-2", "IfcRailing", &fence(45.0), &low),
        ["broken"]
    );
}
