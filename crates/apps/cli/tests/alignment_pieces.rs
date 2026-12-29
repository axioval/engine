//! `axioval check` of an alignment piece by piece (#635) end to end through the
//! real binary: a road over a crest, its superelevation turning over.
#![allow(missing_docs)]

mod drawn;

use drawn::{Drawing, compared, member, metres, number, outcomes, over};
use serde_json::{Value, json};

/// A straight road 300 m long, rising by 2 % to 100 m, over a parabolic crest
/// of radius 2500 m to a fall of 2 % at 200 m and on. Its superelevation, 0.09 m
/// over a width of 3.6 m, turns from one side to the other between `turning`.
fn road(turning: [f64; 2]) -> Drawing {
    let [from, to] = turning;
    let width = to - from;
    let rest = 300.0 - to;
    Drawing::given(
        "IFC4X3_ADD2",
        &format!(
            "#4=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #5=IFCAXIS2PLACEMENT3D(#4,$,$);\n\
             #7=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-6,#5,$);\n\
             #9001=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #9002=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
             #9003=IFCUNITASSIGNMENT((#9001,#9002));\n\
             #9004=IFCPROJECT('0000000000000000009004',$,'P',$,$,$,$,(#7),#9003);\n\
             #100=IFCCARTESIANPOINT((0.,0.));\n\
             #101=IFCALIGNMENTHORIZONTALSEGMENT($,$,#100,0.,0.,0.,300.,$,.LINE.);\n\
             #104=IFCCARTESIANPOINT((300.,0.));\n\
             #105=IFCALIGNMENTHORIZONTALSEGMENT($,$,#104,0.,0.,0.,0.,$,.LINE.);\n\
             #111=IFCALIGNMENTSEGMENT('seg-h-0000000000000001',$,$,$,$,$,$,#101);\n\
             #115=IFCALIGNMENTSEGMENT('seg-h-0000000000000003',$,$,$,$,$,$,#105);\n\
             #121=IFCALIGNMENTHORIZONTAL('align-horiz-0000000001',$,$,$,$,$,$);\n\
             #122=IFCRELNESTS('nest-h-000000000000001',$,$,$,#121,(#111,#115));\n\
             #200=IFCALIGNMENTVERTICALSEGMENT($,$,0.,100.,50.,0.02,0.02,$,.CONSTANTGRADIENT.);\n\
             #201=IFCALIGNMENTVERTICALSEGMENT($,$,100.,100.,52.,0.02,-0.02,-2500.,.PARABOLICARC.);\n\
             #202=IFCALIGNMENTVERTICALSEGMENT($,$,200.,100.,52.,-0.02,-0.02,$,.CONSTANTGRADIENT.);\n\
             #203=IFCALIGNMENTVERTICALSEGMENT($,$,300.,0.,50.,-0.02,-0.02,$,.CONSTANTGRADIENT.);\n\
             #211=IFCALIGNMENTSEGMENT('seg-v-0000000000000001',$,$,$,$,$,$,#200);\n\
             #212=IFCALIGNMENTSEGMENT('seg-v-0000000000000002',$,$,$,$,$,$,#201);\n\
             #213=IFCALIGNMENTSEGMENT('seg-v-0000000000000003',$,$,$,$,$,$,#202);\n\
             #214=IFCALIGNMENTSEGMENT('seg-v-0000000000000004',$,$,$,$,$,$,#203);\n\
             #221=IFCALIGNMENTVERTICAL('align-vert-00000000001',$,$,$,$,$,$);\n\
             #222=IFCRELNESTS('nest-v-000000000000001',$,$,$,#221,(#211,#212,#213,#214));\n\
             #300=IFCALIGNMENTCANTSEGMENT($,$,0.,{from:?},0.09,0.09,0.,0.,.CONSTANTCANT.);\n\
             #301=IFCALIGNMENTCANTSEGMENT($,$,{from:?},{width:?},0.09,0.,0.,0.09,.LINEARTRANSITION.);\n\
             #302=IFCALIGNMENTCANTSEGMENT($,$,{to:?},{rest:?},0.,0.,0.09,0.09,.CONSTANTCANT.);\n\
             #303=IFCALIGNMENTCANTSEGMENT($,$,300.,0.,0.,$,0.09,$,.CONSTANTCANT.);\n\
             #311=IFCALIGNMENTSEGMENT('seg-c-0000000000000001',$,$,$,$,$,$,#300);\n\
             #312=IFCALIGNMENTSEGMENT('seg-c-0000000000000002',$,$,$,$,$,$,#301);\n\
             #313=IFCALIGNMENTSEGMENT('seg-c-0000000000000003',$,$,$,$,$,$,#302);\n\
             #314=IFCALIGNMENTSEGMENT('seg-c-0000000000000004',$,$,$,$,$,$,#303);\n\
             #321=IFCALIGNMENTCANT('align-cant-00000000001',$,$,$,$,$,$,3.6);\n\
             #322=IFCRELNESTS('nest-c-000000000000001',$,$,$,#321,(#311,#312,#313,#314));\n\
             #401=IFCALIGNMENT('0000000000000000000401',$,$,$,$,$,$,$);\n\
             #402=IFCRELNESTS('nest-a-000000000000001',$,$,$,#401,(#121,#221,#321));\n"
        ),
    )
}

fn check(name: &str, road: &Drawing, requirement: &Value) -> Vec<String> {
    outcomes(name, road, "IfcAlignment", requirement, &[])
}

/// The square of the fall in both directions together, of the values named so.
fn fall(ending: &str) -> Value {
    let squared = |name: &str| {
        let value = member(&format!("{name}{ending}"));
        json!({"kind": "multiply", "left": value, "right": value})
    };
    json!({"kind": "add", "left": squared("gradient"), "right": squared("cant_ratio")})
}

/// Where the superelevation turns over, the gradient keeps water running: at
/// least 0.5 % of fall everywhere, whatever station it is at.
#[test]
fn the_least_fall_is_held_along_the_whole_road() {
    let everywhere = |list: &str| {
        let kept: Vec<Value> = ["", "_start", "_end"]
            .iter()
            .map(|ending| compared(&fall(ending), "greaterThanOrEquals", &number(0.005 * 0.005)))
            .collect();
        over(list, "all", &json!({"kind": "and", "operands": kept}))
    };
    let held: [String; 0] = [];
    let pieces = everywhere("alignment_pieces;step=5");
    // On the even slope the gradient alone is 2 %.
    assert_eq!(check("pieces-slope", &road([20.0, 80.0]), &pieces), held);
    // Turning over on the summit, both are zero at 150 m.
    assert_eq!(
        check("pieces-summit", &road([120.0, 180.0]), &pieces),
        ["broken"]
    );
    // Turning over before the summit leaves a fall at either place. One piece
    // from one to the other cannot tell, short ones can.
    let beside = road([60.0, 180.0]);
    assert_eq!(check("pieces-beside", &beside, &pieces), held);
    let coarse = everywhere("alignment_pieces");
    let found = check("pieces-coarse", &beside, &coarse);
    assert!(found.len() == 1 && found[0] != "broken", "{found:?}");
}

/// The height of the road is a value along it, too.
#[test]
fn the_highest_place_lies_on_the_crest() {
    let highest = |limit: f64| {
        over(
            "alignment_pieces;step=10",
            "all",
            &compared(&member("height"), "lessThanOrEquals", &metres(limit)),
        )
    };
    let road = road([20.0, 80.0]);
    let held: [String; 0] = [];
    // 50 m + 2 m of rise + half of 100 m at a mean of 1 %.
    assert_eq!(check("pieces-height", &road, &highest(52.6)), held);
    assert_eq!(check("pieces-height-2", &road, &highest(51.9)), ["broken"]);
}

/// From every place of the road, an eye 1 m high sees the road's surface as far
/// ahead as a car needs to stop, or to the road's end.
#[test]
fn the_sight_distance_is_held_along_the_whole_road() {
    let needed = |stopping: f64| {
        let ahead = json!({"kind": "min", "operands": [metres(stopping), member("ahead")]});
        over(
            "sight_distances;every=25;eye_height=1;target_height=0.5;range=200",
            "all",
            &compared(&member("distance"), "greaterThanOrEquals", &ahead),
        )
    };
    let road = road([20.0, 80.0]);
    let held: [String; 0] = [];
    // From one grade to the other, 100 m / 2 + (sqrt(1) + sqrt(0.5))^2 / 4 %.
    assert_eq!(check("sights", &road, &needed(122.0)), held);
    assert_eq!(check("sights-2", &road, &needed(123.0)), ["broken"]);
}
