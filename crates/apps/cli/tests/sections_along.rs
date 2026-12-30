//! `axioval check` of bodies followed along an alignment (#642), end to end
//! through the real binary.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, in_the_model, member, metres, outcomes, over};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

/// A road 100 m long and level at the drawing's zero along its x axis.
fn road() -> Drawing {
    let [x, y, z] = in_the_model([0.0; 3]);
    let towards = 0.6_f64.atan2(0.8);
    Drawing::given(
        "IFC4X3_ADD2",
        &format!(
            "#1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #4=IFCDIRECTION((0.,0.,1.));\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
             #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #7=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
             #8=IFCUNITASSIGNMENT((#6,#7));\n\
             #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#8);\n\
             #10=IFCCARTESIANPOINT(({x:?},{y:?},{z:?}));\n\
             #11=IFCDIRECTION((0.8,0.6,0.));\n\
             #12=IFCAXIS2PLACEMENT3D(#10,#4,#11);\n\
             #13=IFCLOCALPLACEMENT($,#12);\n\
             #20=IFCCARTESIANPOINT(({x:?},{y:?}));\n\
             #21=IFCALIGNMENTHORIZONTALSEGMENT($,$,#20,{towards:?},0.,0.,100.,$,.LINE.);\n\
             #22=IFCALIGNMENTSEGMENT('0000000000000000000022',$,$,$,$,$,$,#21);\n\
             #23=IFCCARTESIANPOINT(({:?},{:?}));\n\
             #24=IFCALIGNMENTHORIZONTALSEGMENT($,$,#23,{towards:?},0.,0.,0.,$,.LINE.);\n\
             #25=IFCALIGNMENTSEGMENT('0000000000000000000025',$,$,$,$,$,$,#24);\n\
             #26=IFCALIGNMENTHORIZONTAL('0000000000000000000026',$,$,$,$,$,$);\n\
             #27=IFCRELNESTS('0000000000000000000027',$,$,$,#26,(#22,#25));\n\
             #31=IFCALIGNMENTVERTICALSEGMENT($,$,0.,100.,{z:?},0.,0.,$,.CONSTANTGRADIENT.);\n\
             #32=IFCALIGNMENTSEGMENT('0000000000000000000032',$,$,$,$,$,$,#31);\n\
             #33=IFCALIGNMENTVERTICALSEGMENT($,$,100.,0.,{z:?},0.,0.,$,.CONSTANTGRADIENT.);\n\
             #34=IFCALIGNMENTSEGMENT('0000000000000000000034',$,$,$,$,$,$,#33);\n\
             #35=IFCALIGNMENTVERTICAL('0000000000000000000035',$,$,$,$,$,$);\n\
             #36=IFCRELNESTS('0000000000000000000036',$,$,$,#35,(#32,#34));\n\
             #40=IFCALIGNMENT('0000000000000000000040',$,'road',$,$,$,$,$);\n\
             #41=IFCRELNESTS('0000000000000000000041',$,$,$,#40,(#26,#35));\n",
            x + 80.0,
            y + 60.0
        ),
    )
}

/// A body through sections: how far along, its sides and its heights.
fn swept(drawing: &mut Drawing, sections: &[(f64, [f64; 2], [f64; 2])]) {
    let points: Vec<[f64; 3]> = sections
        .iter()
        .flat_map(|&(x, y, z)| {
            [
                [x, y[0], z[0]],
                [x, y[1], z[0]],
                [x, y[1], z[1]],
                [x, y[0], z[1]],
            ]
        })
        .collect();
    let last = 4 * (sections.len() - 1);
    let mut faces = vec![
        [0, 2, 1],
        [0, 3, 2],
        [last, last + 1, last + 2],
        [last, last + 2, last + 3],
    ];
    for from in (0..last).step_by(4) {
        for side in 0..4 {
            let (a, b) = (from + side, from + (side + 1) % 4);
            faces.extend([[a, b, b + 4], [a, b + 4, a + 4]]);
        }
    }
    drawing.meshed("IFCSLAB", &points, &faces, "$,$");
}

fn near(field: &str, at: f64) -> Value {
    json!({"kind": "between", "operand": member(field), "low": metres(at - 1e-3),
           "high": metres(at + 1e-3)})
}

fn every(more: &str, conditions: &[Value]) -> Value {
    over(
        &format!("sections_along;alignment=IfcAlignment{more}"),
        "all",
        &json!({"kind": "and", "operands": conditions}),
    )
}

#[test]
fn a_lane_is_as_wide_as_its_narrowest_place() {
    let mut drawing = road();
    let deep = [-0.2, 0.0];
    swept(
        &mut drawing,
        &[
            (10.0, [0.0, 3.5], deep),
            (40.0, [0.0, 3.5], deep),
            (47.0, [0.0, 2.75], deep),
            (60.0, [0.0, 3.5], deep),
        ],
    );
    let check = |name: &str, rule: &Value| outcomes(name, &drawing, "IfcSlab", rule, &[]);
    let there = every(
        "",
        &[
            near("least_width", 2.75),
            near("least_width_station", 47.0),
            near("start", 10.0),
            near("end", 60.0),
        ],
    );
    assert_eq!(check("lane", &there), held());
    let wide = |more: &str| {
        every(
            more,
            &[compared(
                &member("least_width"),
                "greaterThanOrEquals",
                &metres(3.49),
            )],
        )
    };
    assert_eq!(check("lane-2", &wide("")), ["broken"]);
    assert_eq!(check("lane-3", &wide(";from=12;to=40")), held());
}

#[test]
fn a_haunched_deck_is_as_deep_as_stated_at_its_middle() {
    let mut drawing = road();
    let sides = [-5.0, 5.0];
    swept(
        &mut drawing,
        &[
            (0.0, sides, [-3.0, 0.0]),
            (50.0, sides, [-1.2, 0.0]),
            (100.0, sides, [-3.0, 0.0]),
        ],
    );
    let rule = every(
        "",
        &[
            near("least_height", 1.2),
            near("least_height_station", 50.0),
            near("greatest_underside", -1.2),
        ],
    );
    assert_eq!(outcomes("deck", &drawing, "IfcSlab", &rule, &[]), held());
}

/// Every value along an alignment is read of the one a selector picks as of
/// the one its class names: `outcomes` holds each both ways (#696).
#[test]
fn values_along_an_alignment_take_a_selector_for_it() {
    let mut drawing = road();
    swept(
        &mut drawing,
        &[
            (40.0, [-1.0, 1.0], [0.0, 2.0]),
            (60.0, [-1.0, 1.0], [0.0, 2.0]),
        ],
    );
    for (name, least) in [
        ("station;alignment=IfcAlignment", Some(0.0)),
        ("body_station;alignment=IfcAlignment;end=low", Some(39.0)),
        ("offset;alignment=IfcAlignment", None),
        ("height_above_gradient;alignment=IfcAlignment", None),
        ("alignment_gradient;alignment=IfcAlignment", None),
        ("alignment_curvature;alignment=IfcAlignment", None),
        ("alignment_radius;alignment=IfcAlignment", None),
        ("alignment_cant;alignment=IfcAlignment", None),
        ("alignment_vertical_curvature;alignment=IfcAlignment", None),
        (
            "station_section_area;alignment=IfcAlignment;station=50",
            None,
        ),
        (
            "station_section_thickness;alignment=IfcAlignment;station=50",
            None,
        ),
    ] {
        let read = json!({"kind": "property", "propertySet": "axioval:measured", "property": name});
        let requirement = match least {
            Some(least) => compared(&read, "greaterThanOrEquals", &metres(least)),
            None => json!({"kind": "isDefined", "operand": read}),
        };
        let test = name.split(';').next().unwrap();
        outcomes(test, &drawing, "IfcElement", &requirement, &[]);
    }
    let near = json!({"kind": "property", "propertySet": "axioval:measured",
        "property": "body_station;alignment=IfcAlignment;end=low"});
    let near = compared(&near, "greaterThanOrEquals", &metres(39.0));
    assert_eq!(outcomes("near", &drawing, "IfcElement", &near, &[]), held());
}
