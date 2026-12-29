//! `axioval check` of how alignments cross and how far apart they run (#653),
//! end to end through the real binary.
#![allow(missing_docs)]

mod drawn;

use std::fmt::Write as _;

use drawn::{Drawing, compared, drawn as picked, member, metres, number, outcomes, over};
use serde_json::{Value, json};

fn held() -> Vec<String> {
    Vec::new()
}

/// One stretch of an alignment in plan: how long, and with which radius,
/// positive to the left, none on a straight.
type Part = (f64, Option<f64>);

/// A site of alignments, each named by its number.
struct Site(String, usize);

impl Site {
    fn new() -> Self {
        Self(
            "#4=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #5=IFCAXIS2PLACEMENT3D(#4,$,$);\n\
             #7=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-6,#5,$);\n\
             #9001=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #9002=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
             #9003=IFCUNITASSIGNMENT((#9001,#9002));\n\
             #9004=IFCPROJECT('0000000000000000009004',$,'P',$,$,$,$,(#7),#9003);\n"
                .to_owned(),
            10_000,
        )
    }

    /// An alignment from a point in a direction in degrees, level at `height`.
    fn line(&mut self, from: [f64; 2], towards: f64, parts: &[Part], height: f64) -> usize {
        let own = self.1;
        self.1 += 1000;
        let ([mut x, mut y], mut angle) = (from, towards.to_radians());
        let (mut segments, mut whole) = (Vec::new(), 0.0);
        let ends = [(0.0, None)];
        for (index, &(length, radius)) in parts.iter().chain(&ends).enumerate() {
            let at = own + 10 * (index + 1);
            let kind = if radius.is_some() {
                "CIRCULARARC"
            } else {
                "LINE"
            };
            let r = radius.unwrap_or(0.0);
            write!(
                self.0,
                "#{at}=IFCCARTESIANPOINT(({x:?},{y:?}));\n\
                 #{}=IFCALIGNMENTHORIZONTALSEGMENT($,$,#{at},{angle:?},{r:?},{r:?},{length:?},$,.{kind}.);\n\
                 #{}=IFCALIGNMENTSEGMENT('{:022}',$,$,$,$,$,$,#{});\n",
                at + 1,
                at + 2,
                at + 2,
                at + 1
            )
            .unwrap();
            segments.push(format!("#{}", at + 2));
            whole += length;
            if let Some(radius) = radius {
                let turned = angle + length / radius;
                x += radius * (turned.sin() - angle.sin());
                y -= radius * (turned.cos() - angle.cos());
                angle = turned;
            } else {
                x += length * angle.cos();
                y += length * angle.sin();
            }
        }
        let v = own + 500;
        write!(
            self.0,
            "#{v}=IFCALIGNMENTVERTICALSEGMENT($,$,0.,{whole:?},{height:?},0.,0.,$,.CONSTANTGRADIENT.);\n\
             #{}=IFCALIGNMENTVERTICALSEGMENT($,$,{whole:?},0.,{height:?},0.,0.,$,.CONSTANTGRADIENT.);\n\
             #{}=IFCALIGNMENTSEGMENT('{:022}',$,$,$,$,$,$,#{v});\n\
             #{}=IFCALIGNMENTSEGMENT('{:022}',$,$,$,$,$,$,#{});\n\
             #{}=IFCALIGNMENTHORIZONTAL('{:022}',$,$,$,$,$,$);\n\
             #{}=IFCRELNESTS('{:022}',$,$,$,#{},({}));\n\
             #{}=IFCALIGNMENTVERTICAL('{:022}',$,$,$,$,$,$);\n\
             #{}=IFCRELNESTS('{:022}',$,$,$,#{},(#{},#{}));\n\
             #{own}=IFCALIGNMENT('{own:022}',$,'{own}',$,$,$,$,$);\n\
             #{}=IFCRELNESTS('{:022}',$,$,$,#{own},(#{},#{}));\n",
            v + 1, v + 2, v + 2, v + 3, v + 3, v + 1, v + 4, v + 4, v + 5, v + 5, v + 4,
            segments.join(","), v + 6, v + 6, v + 7, v + 7, v + 6, v + 2, v + 3, v + 8, v + 8,
            v + 4, v + 6
        )
        .unwrap();
        own
    }

    /// A thing standing beside, by its corners.
    fn proxy(&mut self, [x, y, z]: [[f64; 2]; 3]) {
        let own = self.1;
        self.1 += 1000;
        let [cx, cy] = [x, y].map(|[a, b]| f64::midpoint(a, b));
        writeln!(
            self.0,
            "#{}=IFCCARTESIANPOINT(({cx:?},{cy:?}));\n\
             #{}=IFCAXIS2PLACEMENT2D(#{},$);\n\
             #{}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#{},{:?},{:?});\n\
             #{}=IFCCARTESIANPOINT((0.,0.,{:?}));\n\
             #{}=IFCAXIS2PLACEMENT3D(#{},$,$);\n\
             #{}=IFCDIRECTION((0.,0.,1.));\n\
             #{}=IFCEXTRUDEDAREASOLID(#{},#{},#{},{:?});\n\
             #{}=IFCSHAPEREPRESENTATION(#7,'Body','SweptSolid',(#{}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
             #{}=IFCLOCALPLACEMENT($,#5);\n\
             #{own}=IFCBUILDINGELEMENTPROXY('{own:022}',$,'{own}',$,$,#{},#{},$,$);",
            own + 1,
            own + 2,
            own + 1,
            own + 3,
            own + 2,
            x[1] - x[0],
            y[1] - y[0],
            own + 4,
            z[0],
            own + 5,
            own + 4,
            own + 6,
            own + 7,
            own + 3,
            own + 5,
            own + 6,
            z[1] - z[0],
            own + 8,
            own + 7,
            own + 9,
            own + 8,
            own + 10,
            own + 10,
            own + 9
        )
        .unwrap();
    }

    /// What `rule` finds at the alignment `own`, `others` compared with.
    fn check(&self, name: &str, own: usize, others: &[usize], rule: &Value) -> Vec<String> {
        let drawing = Drawing::given("IFC4X3_ADD2", &self.0);
        let named = json!({"kind": "property", "propertySet": "axioval:attributes",
                           "property": "axioval:drawn.name"});
        let own = json!({"kind": "literal", "value": {"type": "string", "value": own.to_string()}});
        let rule = json!({"kind": "if", "branches": [
            {"when": compared(&named, "equals", &own), "then": rule}],
            "else": drawn::truth(true)});
        outcomes(
            name,
            &drawing,
            "IfcAlignment",
            &rule,
            &[("others", picked(others))],
        )
    }
}

fn near(field: &str, at: f64) -> Value {
    json!({"kind": "between", "operand": member(field), "low": metres(at - 1e-3),
           "high": metres(at + 1e-3)})
}

fn degrees(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "quantity", "value": value.to_radians(), "unit": "rad"}})
}

fn angled(low: f64, high: f64) -> Value {
    json!({"kind": "between", "operand": member("angle"), "low": degrees(low), "high": degrees(high)})
}

const LIST: &str = "alignment_crossings;with=@others";

fn how_many(count: f64) -> Value {
    let one = over(LIST, "sum", &number(1.0));
    compared(&one, "equals", &number(count))
}

fn every(conditions: &[Value]) -> Value {
    over(LIST, "all", &json!({"kind": "and", "operands": conditions}))
}

/// A road meets a railway at 60 degrees, 5 m below it.
#[test]
fn a_road_crosses_a_railway() {
    let mut site = Site::new();
    let rail = site.line([0.0, 0.0], 0.0, &[(500.0, None)], 105.0);
    let (sin, cos) = 60.0_f64.to_radians().sin_cos();
    let start = [200.0 - 100.0 * cos, -100.0 * sin];
    let road = site.line(start, 60.0, &[(300.0, None)], 100.0);
    let there = every(&[
        near("station", 100.0),
        near("other_station", 200.0),
        angled(59.99, 60.01),
        near("height", 5.0),
        near("x", 200.0),
        near("y", 0.0),
    ]);
    assert_eq!(site.check("road", road, &[rail], &how_many(1.0)), held());
    assert_eq!(site.check("road-2", road, &[rail], &there), held());
    let steep = every(&[angled(61.0, 90.0)]);
    assert_eq!(site.check("road-3", road, &[rail], &steep), ["broken"]);
    // Off the stations asked for it is none.
    let none = |more: &str| {
        let count = over(&format!("{LIST}{more}"), "sum", &number(1.0));
        compared(&count, "equals", &number(0.0))
    };
    assert_eq!(site.check("road-4", road, &[rail], &none(";to=99")), held());
    assert_eq!(
        site.check("road-5", road, &[rail], &none(";to=101")),
        ["broken"]
    );
}

/// A straight way cuts across a bend twice, at the same angle, and a side road
/// ends on the main one.
#[test]
fn a_bend_is_crossed_twice_and_a_side_road_ends_on_the_main_one() {
    let mut site = Site::new();
    // From (0, 0) round to the left with a radius of 100 m: a half circle.
    let half = 100.0 * std::f64::consts::PI;
    let bend = site.line([0.0, 0.0], 0.0, &[(half, Some(100.0))], 0.0);
    // At x = 60: 20 m and 180 m up, 36.87 degrees along the circle.
    let way = site.line([60.0, -50.0], 90.0, &[(400.0, None)], 0.0);
    assert_eq!(site.check("bend", way, &[bend], &how_many(2.0)), held());
    let angle = 90.0 - 0.6_f64.asin().to_degrees();
    let twice = every(&[angled(angle - 0.01, angle + 0.01)]);
    assert_eq!(site.check("bend-2", way, &[bend], &twice), held());
    let branch = site.line([160.0, 100.0], 180.0, &[(60.0, None)], 0.0);
    assert_eq!(site.check("side", branch, &[bend], &how_many(1.0)), held());
    let square = every(&[angled(89.9, 90.0), near("station", 60.0)]);
    assert_eq!(site.check("side-2", branch, &[bend], &square), held());
}

/// A side road ends on a main one that bends; a car, a hedge and a crown stand
/// beside.
#[test]
fn a_junction_keeps_its_sight_field_free() {
    let mut site = Site::new();
    let main = site.line([0.0, 0.0], 0.0, &[(100.0, None)], 100.0);
    let branch = site.line([50.0, 0.0], 90.0, &[(40.0, None)], 100.0);
    let field = |high: f64| {
        format!(
            "sight_field_bodies;with=@others;bodies=IfcBuildingElementProxy;back=10;reach=30;low=0.8;high={high}"
        )
    };
    let count = |high: f64| over(&field(high), "sum", &number(1.0));
    site.proxy([[40.0, 44.0], [4.0, 6.0], [100.0, 101.5]]);
    site.proxy([[52.0, 56.0], [4.0, 6.0], [100.0, 100.7]]);
    site.proxy([[52.0, 56.0], [4.0, 6.0], [102.6, 108.0]]);
    site.proxy([[20.0, 30.0], [8.0, 8.2], [100.0, 103.0]]);
    let only = |high: f64, of: f64| compared(&count(high), "equals", &number(of));
    assert_eq!(
        site.check("sight", branch, &[main], &only(2.5, 1.0)),
        held()
    );
    assert_eq!(
        site.check("sight-2", branch, &[main], &only(3.0, 2.0)),
        held()
    );
    let there = over(
        &field(2.5),
        "all",
        &json!({"kind": "and", "operands": [near("station", 0.0), near("eye_station", 10.0)]}),
    );
    assert_eq!(site.check("sight-3", branch, &[main], &there), held());
    // The main road is seen from either side of the crossing it goes through.
    let short = site.line([90.0, -5.0], 90.0, &[(40.0, None)], 100.0);
    let found = site.check("sight-4", short, &[main], &only(2.5, 0.0));
    assert!(found.len() == 1 && found[0].contains("5.00"), "{found:?}");
}

/// Two tracks 4 m apart through a bend, running apart on the straight after.
#[test]
fn tracks_keep_their_distance_until_they_run_apart() {
    let mut site = Site::new();
    let own = site.line([0.0, 0.0], 0.0, &[(100.0, None), (200.0, Some(300.0))], 0.0);
    let inner = 200.0 * 296.0 / 300.0;
    let other = site.line([0.0, 4.0], 0.0, &[(100.0, None), (inner, Some(296.0))], 0.0);
    let spacing = |more: &str, conditions: &[Value]| {
        over(
            &format!("alignment_spacing;with=@others{more}"),
            "all",
            &json!({"kind": "and", "operands": conditions}),
        )
    };
    let beside = spacing("", &[near("least", 4.0), near("greatest", 4.0)]);
    assert_eq!(site.check("tracks", own, &[other], &beside), held());
    assert_eq!(
        site.check("tracks-2", own, &[other], &how_many(0.0)),
        held()
    );
    // Off by one in a hundred over 300 m.
    let apart = site.line(
        [0.0, -4.0],
        -0.01_f64.asin().to_degrees(),
        &[(300.0, None)],
        0.0,
    );
    let straight = site.line([0.0, 0.0], 0.0, &[(300.0, None)], 0.0);
    let opens = spacing(
        ";from=100;to=200",
        &[
            json!({"kind": "between", "operand": member("least"), "low": metres(4.99), "high": metres(5.01)}),
            json!({"kind": "between", "operand": member("greatest"), "low": metres(5.99), "high": metres(6.01)}),
            near("least_station", 100.0),
            near("greatest_station", 200.0),
        ],
    );
    assert_eq!(site.check("tracks-3", straight, &[apart], &opens), held());
    let tight = spacing(
        "",
        &[compared(
            &member("least"),
            "greaterThanOrEquals",
            &metres(4.01),
        )],
    );
    assert_eq!(
        site.check("tracks-4", straight, &[apart], &tight),
        ["broken"]
    );
}
