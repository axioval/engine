//! `axioval check` of rules over structural grids (#591) end to end through the
//! real binary: columns and walls set out on a turned grid, a radial one and two
//! grids of one model, in millimetres.
#![allow(missing_docs)]

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use axioval::ifc::IFC4_TYPE_SYSTEM;
use serde_json::{Value, json};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/schema-v0.1.0"
);

/// A capability's full parameter signature as the registry declares it.
fn registry_signature(capability: &str) -> Value {
    let registry = axioval::default_registry().unwrap();
    registry
        .get(capability)
        .unwrap()
        .parameters()
        .into_iter()
        .map(|parameter| {
            let id = parameter.name.clone();
            let declared = json!({"id": id, "name": {"default": id, "translations": {}},
                       "kind": parameter.parameter_type.package_kind(),
                       "required": parameter.required, "allowedValues": [], "citations": []});
            (id, declared)
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Every `kind` of `model` checked against `requirement`: the report.
fn check(name: &str, model: &str, kind: &str, requirement: &Value, geometry: bool) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    definitions["objectTypes"]["axioval:example.ifc.subject"] = json!({
        "id": "axioval:example.ifc.subject",
        "name": {"default": kind, "translations": {}},
        "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": kind}],
        "citations": [],
    });
    let capability = "axioval:capability.expression";
    definitions["definitions"]["axioval:example.under-test"] = json!({
        "id": "axioval:example.under-test",
        "name": {"default": "Under test", "translations": {}},
        "description": {"default": "The capability under test.", "translations": {}},
        "capability": capability,
        "parameters": registry_signature(capability),
        "citations": [],
        "tags": [],
    });
    let mut ruleset = read("ruleset.json");
    ruleset["schemaVersion"] = json!("0.2.0");
    let rule = &mut ruleset["root"]["rules"][0];
    rule["id"] = json!("under-test");
    rule["definitionId"] = json!("axioval:example.under-test");
    rule["parameters"] = json!({
        "requirement": {"type": "expression", "value": requirement},
        "message": {"type": "string", "value": "{value}"},
    });
    rule["applicability"]["groups"]["walls"]["selector"] = json!({
        "kind": "entityType", "objectType": "axioval:example.ifc.subject", "includeSubtypes": true});
    std::fs::write(dir.join("definitions.json"), definitions.to_string()).unwrap();
    std::fs::write(dir.join("ruleset.json"), ruleset.to_string()).unwrap();
    std::fs::write(dir.join("model.ifc"), model).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .current_dir(&dir)
        .args(["check", "--model", "model.ifc"])
        .args(["--definitions", "definitions.json"])
        .args(["--ruleset", "ruleset.json", "--report", "result.json"])
        .args(geometry.then_some("--geometry"))
        .output()
        .unwrap();
    let text = std::fs::read_to_string(dir.join("result.json"))
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let result: Value = serde_json::from_str(&text).unwrap();
    result["report"].clone()
}

/// The objects found, with their messages.
fn findings(report: &Value) -> Vec<(String, String)> {
    let mut found: Vec<_> = report["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|finding| {
            (
                finding["object_id"]["local_id"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
                finding["message"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    found.sort();
    found
}

fn found(report: &Value) -> Vec<String> {
    assert_eq!(report["not_evaluated"], json!([]), "{report:#}");
    findings(report).into_iter().map(|(id, _)| id).collect()
}

/// A model under construction, everything on the placement `#9`: turned by
/// (0.6, 0.8) and moved to `at`, in millimetres.
struct Model {
    data: String,
    next: u32,
}

impl Model {
    fn at([x, y]: [f64; 2]) -> Self {
        Self {
            data: format!(
                "#1=IFCCARTESIANPOINT((0.,0.,0.));\n\
                 #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
                 #3=IFCDIRECTION((0.,0.,1.));\n\
                 #4=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
                 #5=IFCUNITASSIGNMENT((#4,#12));\n\
                 #12=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
                 #6=IFCDIRECTION((0.6,0.8,0.));\n\
                 #7=IFCCARTESIANPOINT(({x:.1},{y:.1},0.));\n\
                 #8=IFCAXIS2PLACEMENT3D(#7,#3,#6);\n\
                 #9=IFCLOCALPLACEMENT($,#8);\n\
                 #10=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
                 #11=IFCPROJECT('0000000000000000000011',$,'P',$,$,$,$,(#10),#5);\n",
            ),
            next: 100,
        }
    }

    fn add(&mut self, entity: &str) -> u32 {
        self.next += 1;
        writeln!(self.data, "#{}={entity};", self.next).unwrap();
        self.next
    }

    fn point(&mut self, [x, y]: [f64; 2]) -> u32 {
        self.add(&format!("IFCCARTESIANPOINT(({x:.4},{y:.4}))"))
    }

    fn line(&mut self, from: [f64; 2], to: [f64; 2]) -> u32 {
        let (from, to) = (self.point(from), self.point(to));
        self.add(&format!("IFCPOLYLINE((#{from},#{to}))"))
    }

    fn axis(&mut self, tag: &str, curve: u32) -> String {
        format!(
            "#{}",
            self.add(&format!("IFCGRIDAXIS('{tag}',#{curve},.T.)"))
        )
    }

    fn grid(&mut self, name: &str, u: &[String], v: &[String]) {
        let id = self.next + 1;
        self.add(&format!(
            "IFCGRID('{id:022}',$,'{name}',$,$,#9,$,({}),({}),$,$)",
            u.join(","),
            v.join(",")
        ));
    }

    /// Axes A and B along x at y 0 and 5 m, 1 to 3 along y at x 0, 6 and
    /// 12 m, from `corner`, drawn a metre beyond.
    fn square(&mut self, name: &str, [x0, y0]: [f64; 2]) {
        let mut u = Vec::new();
        for (tag, y) in [("A", 0.0), ("B", 5000.0)] {
            let curve = self.line([x0 - 1000.0, y0 + y], [x0 + 13_000.0, y0 + y]);
            u.push(self.axis(tag, curve));
        }
        let mut v = Vec::new();
        for (tag, x) in [("1", 0.0), ("2", 6000.0), ("3", 12_000.0)] {
            let curve = self.line([x0 + x, y0 - 1000.0], [x0 + x, y0 + 6000.0]);
            v.push(self.axis(tag, curve));
        }
        self.grid(name, &u, &v);
    }

    /// A box about `centre`, its placement's origin at one corner, as the
    /// product `#id`.
    fn solid(&mut self, id: u32, entity: &str, centre: [f64; 2], size: [f64; 2]) {
        let [x, y] = [0, 1].map(|axis| centre[axis] - size[axis] / 2.0);
        let corner = self.add(&format!("IFCCARTESIANPOINT(({x:.4},{y:.4},0.))"));
        let frame = self.add(&format!("IFCAXIS2PLACEMENT3D(#{corner},$,$)"));
        let placement = self.add(&format!("IFCLOCALPLACEMENT(#9,#{frame})"));
        let middle = self.point([size[0] / 2.0, size[1] / 2.0]);
        let position = self.add(&format!("IFCAXIS2PLACEMENT2D(#{middle},$)"));
        let profile = self.add(&format!(
            "IFCRECTANGLEPROFILEDEF(.AREA.,$,#{position},{:.1},{:.1})",
            size[0], size[1]
        ));
        let body = self.add(&format!("IFCEXTRUDEDAREASOLID(#{profile},#2,#3,3000.)"));
        let shape = self.add(&format!(
            "IFCSHAPEREPRESENTATION(#10,'Body','SweptSolid',(#{body}))"
        ));
        let definition = self.add(&format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}))"));
        writeln!(
            self.data,
            "#{id}={entity}('{id:022}',$,$,$,$,#{placement},#{definition},$,$);"
        )
        .unwrap();
    }

    fn column(&mut self, id: u32, centre: [f64; 2]) {
        self.solid(id, "IFCCOLUMN", centre, [300.0, 300.0]);
    }

    fn text(&self) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
            self.data
        )
    }
}

fn field(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "axioval:member", "property": name})
}

fn quantity(value: f64, unit: &str) -> Value {
    json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": unit}})
}

fn at_most(left: &Value, right: &Value) -> Value {
    json!({"kind": "compare", "operator": "lessThanOrEquals", "left": left, "right": right})
}

/// The object lies within a centimetre of `value`.
fn on(value: &str) -> Value {
    let measured = json!({"kind": "property", "propertySet": "axioval:measured",
                          "property": value, "label": "value"});
    at_most(&measured, &quantity(10.0, "mm"))
}

/// The name of the nearest crossing, never `none`.
fn nearest(list: &str) -> Value {
    json!({"kind": "compare", "operator": "equals",
        "left": {"kind": "argmin", "over": {"kind": "measured", "name": list},
                 "by": field("distance"), "value": field("crossing"), "label": "value"},
        "right": {"kind": "literal", "value": {"type": "string", "value": "none"}}})
}

const PLACES: [[f64; 2]; 2] = [[2000.0, -3000.0], [350_000_000.0, 5_600_000_000.0]];

#[test]
fn every_column_stands_on_a_crossing() {
    for (k, at) in PLACES.into_iter().enumerate() {
        let mut model = Model::at(at);
        model.square("G", [0.0, 0.0]);
        model.column(20, [0.0, 0.0]);
        model.column(21, [6000.0, 5000.0]);
        // 5 mm off, 40 mm off, and on an axis between two crossings.
        model.column(22, [12_003.0, 4.0]);
        model.column(23, [12_040.0, 5000.0]);
        model.column(24, [3000.0, 5000.0]);
        let text = model.text();
        let name = format!("grid-columns-{k}");
        let crossing = on("grid_distance;to=crossing");
        let report = check(&name, &text, "IfcColumn", &crossing, true);
        assert_eq!(found(&report), ["#23", "#24"], "{at:?}");
        let report = check(&name, &text, "IfcColumn", &on("grid_distance"), true);
        assert_eq!(found(&report), Vec::<String>::new(), "{at:?}");
        let report = check(&name, &text, "IfcColumn", &nearest("grid_crossings"), true);
        let open = report["not_evaluated"].as_array().unwrap();
        // The column between two crossings is equally near both.
        assert_eq!(open.len(), 1, "{report:#}");
        assert_eq!(open[0]["object_id"]["local_id"], "#24");
        let named: Vec<String> = findings(&report).into_iter().map(|(_, m)| m).collect();
        assert_eq!(named, ["`A/1`", "`B/2`", "`A/3`", "`B/3`"], "{report:#}");
    }
}

/// Without geometry a column is taken at its placement, here a corner.
#[test]
fn a_placement_is_measured_without_geometry() {
    let mut model = Model::at(PLACES[0]);
    model.square("G", [0.0, 0.0]);
    model.column(20, [150.0, 150.0]);
    model.column(21, [6000.0, 5000.0]);
    let requirement = on("grid_distance;to=crossing;of=placement");
    let report = check(
        "grid-placement",
        &model.text(),
        "IfcColumn",
        &requirement,
        false,
    );
    assert_eq!(found(&report), ["#21"]);
    let report = check(
        "grid-placement",
        &model.text(),
        "IfcColumn",
        &on("grid_distance;to=crossing"),
        false,
    );
    assert_eq!(report["findings"], json!([]), "{report:#}");
    assert!(!report["not_evaluated"].as_array().unwrap().is_empty());
}

/// A wall runs along an axis where one lies near and parallel, whatever other
/// axis its middle meets.
#[test]
fn a_wall_runs_along_an_axis() {
    let mut model = Model::at(PLACES[1]);
    model.square("G", [0.0, 0.0]);
    let wall = "IFCWALL";
    // Along B, its middle on 2; square to B, its middle on it between axes;
    // along 3; and 0.3 m beside A.
    model.solid(20, wall, [6000.0, 5000.0], [8000.0, 200.0]);
    model.solid(21, wall, [3000.0, 5000.0], [200.0, 1500.0]);
    model.solid(22, wall, [12_000.0, 2500.0], [200.0, 5000.0]);
    model.solid(23, wall, [3000.0, 300.0], [4000.0, 200.0]);
    let runs = json!({"kind": "aggregate", "function": "any",
        "over": {"kind": "measured", "name": "grid_axes"},
        "value": {"kind": "and", "operands": [
            at_most(&field("distance"), &quantity(10.0, "mm")),
            at_most(&field("angle"), &quantity(0.5, "deg"))]}});
    let report = check("grid-walls", &model.text(), "IfcWall", &runs, true);
    assert_eq!(found(&report), ["#21", "#23"]);
}

/// The numbered axes stand 6 m apart: the difference of their offsets.
#[test]
fn the_spacing_of_the_axes_is_read_from_their_offsets() {
    let mut model = Model::at(PLACES[1]);
    model.square("G", [0.0, 0.0]);
    model.column(20, [1234.0, 987.0]);
    let numbered = |value: &Value, other: &Value| {
        json!({"kind": "if", "branches": [{
            "when": {"kind": "compare", "operator": "equals", "left": field("family"),
                "right": {"kind": "literal", "value": {"type": "string", "value": "v"}}},
            "then": value}], "else": other})
    };
    // From the first numbered axis to the last.
    let span = |function: &str, other: f64| {
        json!({"kind": "aggregate", "function": function,
            "over": {"kind": "measured", "name": "grid_axes"},
            "value": numbered(&field("offset"), &quantity(other, "m"))})
    };
    let across = json!({"kind": "subtract",
        "left": span("max", -1000.0), "right": span("min", 1000.0)});
    for (limit, fails) in [(12.001, 0), (11.999, 1)] {
        let requirement = at_most(&across, &quantity(limit, "m"));
        let report = check(
            "grid-spacing",
            &model.text(),
            "IfcColumn",
            &requirement,
            true,
        );
        assert_eq!(found(&report).len(), fails, "{limit}: {report:#}");
    }
}

/// Rings of 5 and 10 m, the outer a trimmed quarter, and rays every 45
/// degrees.
fn radial() -> Model {
    let mut model = Model::at(PLACES[0]);
    let centre = model.point([20_000.0, 0.0]);
    let position = model.add(&format!("IFCAXIS2PLACEMENT2D(#{centre},$)"));
    let inner = model.add(&format!("IFCCIRCLE(#{position},5000.)"));
    let outer = model.add(&format!("IFCCIRCLE(#{position},10000.)"));
    let quarter = model.add(&format!(
        "IFCTRIMMEDCURVE(#{outer},(IFCPARAMETERVALUE(0.)),(IFCPARAMETERVALUE(1.5707963267949)),.T.,.PARAMETER.)"
    ));
    let u = [model.axis("A", inner), model.axis("B", quarter)];
    let mut v = Vec::new();
    for (tag, [x, y]) in [
        ("1", [1.0, 0.0]),
        ("2", [0.5_f64.sqrt(); 2]),
        ("3", [-1.0, 0.0]),
    ] {
        let line = model.line(
            [20_000.0 + 1000.0 * x, 1000.0 * y],
            [20_000.0 + 12_000.0 * x, 12_000.0 * y],
        );
        v.push(model.axis(tag, line));
    }
    model.grid("R", &u, &v);
    model
}

#[test]
fn a_radial_grid_is_measured_along_its_arcs() {
    let mut model = radial();
    let diagonal = 10_000.0 * 0.5_f64.sqrt();
    model.column(20, [20_000.0 + diagonal, diagonal]);
    model.column(21, [15_000.0, 0.0]);
    // Where the outer ring would cross ray 3, were it drawn there.
    model.column(22, [10_000.0, 0.0]);
    let crossing = on("grid_distance;to=crossing");
    let report = check("grid-radial", &model.text(), "IfcColumn", &crossing, true);
    assert_eq!(found(&report), ["#22"]);
    let report = check(
        "grid-radial",
        &model.text(),
        "IfcColumn",
        &nearest("grid_crossings"),
        true,
    );
    let named: Vec<String> = findings(&report).into_iter().map(|(_, m)| m).collect();
    assert_eq!(named, ["`B/2`", "`A/3`", "`A/3`"], "{report:#}");
}

#[test]
fn two_grids_are_told_apart_by_name() {
    let mut model = Model::at(PLACES[0]);
    model.square("West", [0.0, 0.0]);
    model.square("East", [30_000.0, 0.0]);
    model.column(20, [30_000.0, 0.0]);
    model.column(21, [0.0, 0.0]);
    let text = model.text();
    let any = check(
        "grid-two",
        &text,
        "IfcColumn",
        &on("grid_distance;to=crossing"),
        true,
    );
    assert_eq!(found(&any), Vec::<String>::new());
    let west = on("grid_distance;to=crossing;grid=West");
    assert_eq!(
        found(&check("grid-two", &text, "IfcColumn", &west, true)),
        ["#20"]
    );
}

/// No grid is no distance, and an axis along a free curve leaves the nearest
/// one unknown.
#[test]
fn no_grid_and_a_free_curve_are_no_distance() {
    let mut without = Model::at(PLACES[0]);
    without.column(20, [0.0, 0.0]);
    let undefined = json!({"kind": "isUndefined", "operand":
        {"kind": "property", "propertySet": "axioval:measured", "property": "grid_distance"}});
    let report = check("grid-none", &without.text(), "IfcColumn", &undefined, true);
    assert_eq!(found(&report), Vec::<String>::new());

    let mut model = Model::at(PLACES[0]);
    let points = [[0.0, 0.0], [5000.0, 0.0], [5000.0, 5000.0]].map(|point| model.point(point));
    let curve = model.add(&format!(
        "IFCPOLYLINE((#{},#{},#{}))",
        points[0], points[1], points[2]
    ));
    let bend = model.axis("A", curve);
    let line = model.line([0.0, -1000.0], [0.0, 1000.0]);
    let straight = model.axis("1", line);
    model.grid("G", &[bend], &[straight]);
    model.column(20, [0.0, 0.0]);
    let report = check(
        "grid-bent",
        &model.text(),
        "IfcColumn",
        &on("grid_distance"),
        true,
    );
    let open = report["not_evaluated"].as_array().unwrap();
    assert_eq!(open.len(), 1, "{report:#}");
    let why = open[0]["message"].as_str().unwrap();
    assert!(why.contains("axis A follows a IFCPOLYLINE"), "{why}");
}
