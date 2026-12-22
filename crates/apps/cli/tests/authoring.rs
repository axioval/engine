//! Rule packages as an author writes them, validated and checked end to end
//! through the real binary: what is refused says what to change.
#![allow(missing_docs)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};

const IFC4: &str = "https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4";

/// The files of one invented case.
struct Case(PathBuf);

impl Case {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("authoring-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    }

    fn packages(&self, definitions: &Value, rules: &[Value]) -> (PathBuf, PathBuf) {
        let ruleset = json!({
            "schemaVersion": "0.1.0",
            "package": package("ex:rules"),
            "definitionPackages": ["ex:definitions"],
            "root": {"id": "root", "name": text("Rules"), "rules": rules, "folders": []},
        });
        (
            self.write("definitions.json", &definitions.to_string()),
            self.write("ruleset.json", &ruleset.to_string()),
        )
    }

    fn validate(&self, definitions: &Value, rules: &[Value]) -> Output {
        let (definitions, ruleset) = self.packages(definitions, rules);
        Command::new(env!("CARGO_BIN_EXE_axioval"))
            .arg("validate")
            .arg("--definitions")
            .arg(definitions)
            .arg("--ruleset")
            .arg(ruleset)
            .output()
            .unwrap()
    }

    fn check(&self, model: &str, definitions: &Value, rules: &[Value]) -> Output {
        self.check_with(model, definitions, rules, &[])
    }

    fn check_with(
        &self,
        model: &str,
        definitions: &Value,
        rules: &[Value],
        flags: &[&str],
    ) -> Output {
        let model = self.write("model.ifc", model);
        let (definitions, ruleset) = self.packages(definitions, rules);
        Command::new(env!("CARGO_BIN_EXE_axioval"))
            .arg("check")
            .arg("--model")
            .arg(model)
            .arg("--definitions")
            .arg(definitions)
            .arg("--ruleset")
            .arg(ruleset)
            .arg("--rule-status")
            .args(flags)
            .output()
            .unwrap()
    }
}

fn text(value: &str) -> Value {
    json!({"default": value, "translations": {}})
}

fn package(id: &str) -> Value {
    json!({
        "id": id, "name": text(id), "version": "0.1.0", "description": text(id), "authors": [],
    })
}

fn concept(id: &str, name: &str) -> Value {
    json!({
        "id": id, "name": text(name), "externalNames": [{"typeSystem": IFC4, "name": name}],
    })
}

/// A definition `ex:requirement` of `capability` with `parameters`, each a
/// name, a kind and whether it is required.
fn definition(capability: &str, parameters: &[(&str, &str, bool)]) -> Value {
    let parameters: serde_json::Map<String, Value> = parameters
        .iter()
        .map(|(name, kind, required)| {
            (
                (*name).to_owned(),
                json!({"id": name, "name": text(name), "kind": kind, "required": required}),
            )
        })
        .collect();
    json!({
        "id": "ex:requirement", "name": text("Requirement"), "description": text("Requirement"),
        "capability": format!("axioval:capability.{capability}"), "parameters": parameters,
    })
}

/// A definition package of the class `ex:object` (the IFC class `class`),
/// the property set `ex:room-data` and `properties` (id, name and kind).
fn definitions(class: &str, properties: &[(&str, &str, &str)], definition: &Value) -> Value {
    let properties: serde_json::Map<String, Value> = properties
        .iter()
        .map(|(id, name, kind)| {
            let mut property = concept(id, name);
            property["valueKind"] = json!(kind);
            ((*id).to_owned(), property)
        })
        .collect();
    json!({
        "schemaVersion": "0.1.0",
        "package": package("ex:definitions"),
        "objectTypes": {"ex:object": concept("ex:object", class)},
        "propertySets": {"ex:room-data": concept("ex:room-data", "Ex_RoomData")},
        "properties": properties,
        "definitions": {"ex:requirement": definition},
    })
}

fn rule(id: &str, parameters: &Value) -> Value {
    json!({
        "id": id, "definitionId": "ex:requirement", "name": text(id), "severity": "error",
        "applicability": {"kind": "entityType", "objectType": "ex:object",
                          "includeSubtypes": true},
        "parameters": parameters,
    })
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn report(output: &Output) -> Value {
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["report"].clone()
}

/// The status of each rule, by rule id.
fn statuses(output: &Output) -> Vec<String> {
    report(output)["rules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rule| rule["status"].as_str().unwrap().to_owned())
        .collect()
}

/// An IFC4 model of one room carrying `Ex_RoomData` with the property
/// `name` of `value`, the project assigning the length unit and `units`.
fn room(name: &str, value: &str, units: &[&str]) -> String {
    let mut assigned = String::from("#6");
    let mut lines = String::new();
    for (index, unit) in units.iter().enumerate() {
        let id = 20 + index;
        write!(assigned, ",#{id}").unwrap();
        writeln!(lines, "#{id}={unit};").unwrap();
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
         FILE_NAME('m','2026-12-08T00:00:00',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\n\
         ENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n#2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCLOCALPLACEMENT($,#2);\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n{lines}\
         #8=IFCUNITASSIGNMENT(({assigned}));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'Example',$,$,$,$,(#5),#8);\n\
         #100=IFCSPACE('0000000000000000000100',$,'Room',$,$,#3,$,$,.ELEMENT.,.SPACE.,$);\n\
         #101=IFCPROPERTYSINGLEVALUE('{name}',$,{value},$);\n\
         #110=IFCPROPERTYSET('0000000000000000000110',$,'Ex_RoomData',$,(#101));\n\
         #111=IFCRELDEFINESBYPROPERTIES('0000000000000000000111',$,$,$,(#100),#110);\n\
         ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

/// A rule of `selector-conformance` asking for a width of at least 1.
fn width_rule(extra: &Value) -> Value {
    let mut parameters = json!({"requirement": {"type": "selector", "value": {
        "kind": "property", "propertySet": "ex:room-data", "property": "ex:width",
        "operator": "greaterThanOrEquals", "value": {"type": "number", "value": 1},
    }}});
    for (name, value) in extra.as_object().unwrap() {
        parameters[name] = value.clone();
    }
    rule("escape-route-width", &parameters)
}

#[test]
fn a_definition_may_leave_out_an_optional_parameter() {
    let case = Case::new("optional");
    let definitions = definitions(
        "IfcSpace",
        &[("ex:width", "Width", "number")],
        &definition("selector-conformance", &[("requirement", "selector", true)]),
    );
    let output = case.validate(&definitions, &[width_rule(&json!({}))]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    for (width, code, status) in [("1.2", 0, "passed"), ("0.8", 3, "failed")] {
        let output = case.check(
            &room("Width", &format!("IFCREAL({width})"), &[]),
            &definitions,
            &[width_rule(&json!({}))],
        );
        assert_eq!(output.status.code(), Some(code), "{}", stderr(&output));
        assert_eq!(statuses(&output), [status]);
    }
    // What the definition leaves out, its rules cannot state.
    let output = case.validate(
        &definitions,
        &[width_rule(
            &json!({"message": {"type": "string", "value": "too narrow"}}),
        )],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains(
            "rule `escape-route-width` states the parameter `message`, which the definition \
             does not declare"
        ),
        "{}",
        stderr(&output)
    );
}

/// A definition may require what its capability leaves optional: a rule
/// stating it is executable, one leaving it out is refused.
#[test]
fn a_definition_may_require_an_optional_parameter() {
    let case = Case::new("stricter");
    let definitions = definitions(
        "IfcSpace",
        &[("ex:width", "Width", "number")],
        &definition(
            "selector-conformance",
            &[
                ("requirement", "selector", true),
                ("message", "string", true),
            ],
        ),
    );
    let stated = width_rule(&json!({"message": {"type": "string", "value": "too narrow"}}));
    let output = case.validate(&definitions, &[stated]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let output = case.validate(&definitions, &[width_rule(&json!({}))]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("`message`"), "{}", stderr(&output));
}

#[test]
fn a_definition_of_other_parameters_is_refused_naming_rule_capability_and_parameters() {
    let case = Case::new("names");
    for (parameters, expected) in [
        (
            vec![("message", "string", false)],
            "it leaves out the required parameter `requirement`",
        ),
        (
            vec![
                ("requirement", "selector", true),
                ("massage", "string", false),
                ("note", "string", false),
            ],
            "it declares the parameters `massage`, `note`, which the capability does not have",
        ),
        (
            vec![("requirements", "selector", true)],
            "it leaves out the required parameter `requirement`; it declares the parameter \
             `requirements`, which the capability does not have",
        ),
        (
            vec![("requirement", "selector", false)],
            "parameter `requirement` must be declared required",
        ),
        (
            vec![("requirement", "string", true)],
            "parameter `requirement` is of another kind",
        ),
    ] {
        let definitions = definitions(
            "IfcSpace",
            &[("ex:width", "Width", "number")],
            &definition("selector-conformance", &parameters),
        );
        let output = case.validate(&definitions, &[width_rule(&json!({}))]);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(
            stderr(&output).trim_end(),
            format!(
                "axioval: definition `ex:requirement` conflicts with capability \
                 `axioval:capability.selector-conformance`: {expected} (used by rule \
                 `escape-route-width`)"
            )
        );
    }
}

/// A definition of an `expression` whose rules state the requirement.
fn requirement() -> Value {
    definition(
        "expression",
        &[
            ("requirement", "expression", true),
            ("deviation", "expression", false),
            ("message", "string", false),
        ],
    )
}

fn expression_rule(id: &str, requirement: &Value) -> Value {
    rule(
        id,
        &json!({"requirement": {"type": "expression", "value": requirement}}),
    )
}

#[test]
fn a_measured_value_without_one_of_its_alternatives_is_refused_when_validated() {
    let case = Case::new("one-of");
    let definitions = definitions("IfcWall", &[], &requirement());
    let read = |name: &str| {
        json!({"kind": "isDefined", "operand": {
            "kind": "property", "propertySet": "axioval:measured", "property": name,
        }})
    };
    for (name, expected) in [
        ("thickness", "`thickness` needs `direction` or `face`"),
        ("extent", "`extent` needs `axis` or `direction`"),
        ("zone_area", "`zone_area` needs `zone` or `stands_in`"),
        (
            "door_clear_width",
            "`door_clear_width` needs `stated`, `from_leaves` or `overall` with `deduction`",
        ),
        (
            "extent;axis=x;direction=1,0,0",
            "`extent` parameter `direction`: it is stated beside `axis`; state only `axis` or \
             `direction`",
        ),
        (
            "mean_terrain_height;terrain=original;outline_path=contains",
            "`mean_terrain_height` parameter `outline_path`: it is taken only with `outline`",
        ),
        (
            "setback_depth;terrain=original;factor=0.4;roof=IfcRoof",
            "`setback_depth` parameter `roof`: it is taken only with `roof_share`",
        ),
    ] {
        let output = case.validate(&definitions, &[expression_rule("measured", &read(name))]);
        assert_eq!(output.status.code(), Some(1), "{name}");
        let refused = stderr(&output);
        assert!(refused.contains("rule `measured`"), "{refused}");
        assert!(refused.contains(expected), "{refused}");
    }
    for name in ["thickness;direction=x", "extent;axis=own_x"] {
        let output = case.validate(&definitions, &[expression_rule("measured", &read(name))]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    }
}

/// `property` of `Ex_RoomData` compared with `limit`.
fn compared(operator: &str, property: &str, limit: &Value) -> Value {
    json!({
        "kind": "compare", "operator": operator,
        "left": {"kind": "property", "propertySet": "ex:room-data", "property": property},
        "right": {"kind": "literal", "value": limit},
    })
}

fn quantity(value: f64, unit: &str) -> Value {
    json!({"type": "quantity", "value": value, "unit": unit})
}

/// What the check says of the room in the first rule's finding.
fn first_finding(output: &Output) -> String {
    report(output)["findings"][0]["message"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Why the check left the room not evaluated, for each rule doing so.
fn open(output: &Output) -> Vec<String> {
    report(output)["not_evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .map(|outcome| outcome["message"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn an_illuminance_limit_is_written_in_lux() {
    let case = Case::new("lux");
    let definitions = definitions(
        "IfcSpace",
        &[("ex:illuminance", "Illuminance", "quantity")],
        &requirement(),
    );
    let model = |value: &str| {
        room(
            "Illuminance",
            &format!("IFCILLUMINANCEMEASURE({value})"),
            &["IFCSIUNIT(*,.ILLUMINANCEUNIT.,$,.LUX.)"],
        )
    };
    let rules: Vec<Value> = ["lx", "lm/m²", "cd/m²"]
        .iter()
        .enumerate()
        .map(|(index, unit)| {
            let limit = quantity(300.0, unit);
            expression_rule(
                &format!("limit-{index}"),
                &compared("greaterThanOrEquals", "ex:illuminance", &limit),
            )
        })
        .collect();
    let output = case.check(&model("500."), &definitions, &rules);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(statuses(&output), ["passed"; 3]);
    let output = case.check(&model("250."), &definitions, &rules);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(statuses(&output), ["failed"; 3]);
    // Restated, the value reads in lux.
    let mut restated = compared(
        "greaterThanOrEquals",
        "ex:illuminance",
        &quantity(300.0, "lx"),
    );
    restated["left"] = json!({
        "kind": "inUnit", "unit": "lx", "label": "stated", "operand": restated["left"].clone(),
    });
    let mut restated = expression_rule("restated", &restated);
    restated["parameters"]["message"] = json!({"type": "string", "value": "only {stated}"});
    let output = case.check(&model("250."), &definitions, &[restated]);
    let finding = first_finding(&output);
    assert!(finding.contains("only 250 lx"), "{finding}");
    // An illuminance is no luminous flux.
    let flux = compared(
        "greaterThanOrEquals",
        "ex:illuminance",
        &quantity(300.0, "lm"),
    );
    let output = case.check(
        &model("500."),
        &definitions,
        &[expression_rule("flux", &flux)],
    );
    assert_eq!(output.status.code(), Some(4), "{}", stderr(&output));
    assert!(
        open(&output)[0].contains("which differ"),
        "{:?}",
        open(&output)
    );
}

/// A room stating a temperature of `value` in the project's unit, degrees
/// Celsius.
fn warm_room(value: &str) -> String {
    room(
        "Temperature",
        &format!("IFCTHERMODYNAMICTEMPERATUREMEASURE({value})"),
        &["IFCSIUNIT(*,.THERMODYNAMICTEMPERATUREUNIT.,$,.DEGREE_CELSIUS.)"],
    )
}

fn temperature_definitions() -> Value {
    definitions(
        "IfcSpace",
        &[("ex:temperature", "Temperature", "quantity")],
        &requirement(),
    )
}

#[test]
fn a_temperature_limit_is_written_in_degrees_celsius() {
    let case = Case::new("celsius");
    let definitions = temperature_definitions();
    let rules: Vec<Value> = [
        ("in-celsius", "greaterThanOrEquals", 18.0, "°C"),
        ("in-ascii", "greaterThanOrEquals", 18.0, "degC"),
        ("in-kelvin", "greaterThanOrEquals", 291.15, "K"),
        ("equal", "equals", 20.0, "°C"),
        ("too-warm", "lessThanOrEquals", 19.9, "°C"),
    ]
    .into_iter()
    .map(|(id, operator, limit, unit)| {
        expression_rule(
            id,
            &compared(operator, "ex:temperature", &quantity(limit, unit)),
        )
    })
    .collect();
    let output = case.check(&warm_room("20."), &definitions, &rules);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    // By rule id: equal, in-ascii, in-celsius, in-kelvin, too-warm.
    assert_eq!(
        statuses(&output),
        ["passed", "passed", "passed", "passed", "failed"]
    );
    assert!(first_finding(&output).contains("293.15 K"));
    // On the limit it holds, a hundredth of a degree below it does not.
    for (stated, status) in [("18.", "passed"), ("17.99", "failed")] {
        let output = case.check(&warm_room(stated), &definitions, &rules[..1]);
        assert_eq!(statuses(&output), [status]);
    }
}

#[test]
fn degrees_celsius_are_refused_wherever_the_offset_would_be_lost() {
    let case = Case::new("celsius-refused");
    let definitions = temperature_definitions();
    let temperature = json!({
        "kind": "property", "propertySet": "ex:room-data", "property": "ex:temperature",
    });
    let literal =
        |value: f64, unit: &str| json!({"kind": "literal", "value": quantity(value, unit)});
    let less = |left: &Value, right: &Value| {
        json!({
            "kind": "compare", "operator": "lessThanOrEquals", "left": left, "right": right,
        })
    };
    let spread = json!({
        "kind": "abs",
        "operand": {"kind": "subtract", "left": temperature, "right": literal(20.0, "°C")},
    });
    let kelvin = literal(5.0, "K");
    for (requirement, expected) in [
        (
            less(&temperature, &literal(5.0, "W/(m²·°C)")),
            "`°C` has an offset",
        ),
        (
            less(&temperature, &literal(5.0, "degC²")),
            "`degC` has an offset",
        ),
        (
            less(
                &json!({"kind": "inUnit", "unit": "°C", "operand": temperature}),
                &literal(20.0, "°C"),
            ),
            "`°C` has an offset",
        ),
        (
            less(&spread, &literal(5.0, "°C")),
            "is compared with what a subtraction leaves",
        ),
        (
            less(
                &json!({"kind": "add", "left": temperature, "right": literal(5.0, "°C")}),
                &literal(300.0, "K"),
            ),
            "is no amount to add",
        ),
        (
            less(
                &json!({
                    "kind": "multiply", "left": literal(20.0, "°C"),
                    "right": {"kind": "literal", "value": {"type": "number", "value": 2}},
                }),
                &kelvin,
            ),
            "is not scaled",
        ),
        (
            less(
                &json!({"kind": "round", "operand": temperature, "step": literal(1.0, "°C")}),
                &kelvin,
            ),
            "is not scaled, summed or rounded",
        ),
    ] {
        let output = case.validate(&definitions, &[expression_rule("refused", &requirement)]);
        assert_eq!(output.status.code(), Some(1), "{requirement}");
        let refused = stderr(&output);
        assert!(
            refused.contains(expected) && refused.contains("`K`"),
            "{refused}"
        );
    }
    // The difference itself is right, stated in kelvin.
    let output = case.check(
        &warm_room("23.5"),
        &definitions,
        &[expression_rule("spread", &less(&spread, &kelvin))],
    );
    assert_eq!(statuses(&output), ["passed"], "{}", stderr(&output));
}

fn level_definitions() -> Value {
    definitions(
        "IfcSpace",
        &[
            ("ex:sound-level", "SoundLevel", "quantity"),
            ("ex:sound-level-number", "SoundLevel", "number"),
        ],
        &requirement(),
    )
}

fn literal(value: &Value) -> Value {
    json!({"kind": "literal", "value": value})
}

/// The room's level, declared a level, so the type checker knows it.
fn typed_level() -> Value {
    json!({"kind": "inUnit", "unit": "dB", "operand": {
        "kind": "property", "propertySet": "ex:room-data", "property": "ex:sound-level",
    }})
}

#[test]
fn a_sound_level_limit_is_written_in_decibels() {
    let case = Case::new("decibels");
    let definitions = level_definitions();
    let limit =
        |operator: &str, value: f64| compared(operator, "ex:sound-level", &quantity(value, "dB"));
    let rules = [
        expression_rule("a-at-most-53", &limit("lessThanOrEquals", 53.0)),
        expression_rule("b-at-most-52", &limit("lessThanOrEquals", 52.0)),
        expression_rule("c-at-most-50", &limit("lessThanOrEquals", 50.0)),
        expression_rule(
            "d-between",
            &json!({
                "kind": "between", "operand": typed_level(),
                "low": literal(&quantity(30.0, "dB")), "high": {
                    "kind": "min", "operands": [
                        literal(&quantity(60.0, "dB")), literal(&quantity(55.0, "dB")),
                    ],
                },
            }),
        ),
        // A plain number is no level; only the read tells.
        expression_rule(
            "e-number",
            &compared(
                "lessThanOrEquals",
                "ex:sound-level",
                &json!({"type": "number", "value": 53}),
            ),
        ),
    ];
    let expected = ["passed", "passed", "failed", "passed", "not_evaluated"];
    let decibel = "IFCCONTEXTDEPENDENTUNIT(#200,.USERDEFINED.,'dB')";
    for (measure, units) in [
        ("IFCSOUNDPRESSURELEVELMEASURE", vec![]),
        ("IFCSOUNDPOWERLEVELMEASURE", vec![]),
        (
            "IFCSOUNDPRESSURELEVELMEASURE",
            vec!["IFCDERIVEDUNIT((#201),.SOUNDPRESSURELEVELUNIT.,$)"],
        ),
    ] {
        let model = room("SoundLevel", &format!("{measure}(52.)"), &units).replace(
            "#100=",
            &format!(
                "#200=IFCDIMENSIONALEXPONENTS(0,0,0,0,0,0,0);\n\
                 #201=IFCDERIVEDUNITELEMENT(#202,1);\n#202={decibel};\n#100="
            ),
        );
        let output = case.check(&model, &definitions, &rules);
        assert_eq!(statuses(&output), expected, "{measure} {}", stderr(&output));
        assert!(first_finding(&output).contains("52 dB"));
        assert!(
            open(&output)[0].contains("which differ"),
            "{:?}",
            open(&output)
        );
    }
}

#[test]
fn a_level_in_another_unit_is_not_evaluated_naming_it() {
    let case = Case::new("no-decibels");
    let limit = compared("lessThanOrEquals", "ex:sound-level", &quantity(53.0, "dB"));
    let model = room(
        "SoundLevel",
        "IFCSOUNDPRESSURELEVELMEASURE(52.)",
        &[
            "IFCDERIVEDUNIT((#21),.SOUNDPRESSURELEVELUNIT.,$)",
            "IFCSIUNIT(*,.PRESSUREUNIT.,$,.PASCAL.)",
        ],
    )
    .replace("#100=", "#201=IFCDERIVEDUNITELEMENT(#21,1);\n#100=")
    .replace("((#21),.SOUND", "((#201),.SOUND");
    let output = case.check(
        &model,
        &level_definitions(),
        &[expression_rule("limit", &limit)],
    );
    assert_eq!(output.status.code(), Some(4), "{}", stderr(&output));
    assert!(
        open(&output)[0].contains("the project's unit #20 is no decibel"),
        "{:?}",
        open(&output)
    );
}

#[test]
fn a_level_is_refused_beside_anything_else_and_never_added() {
    let case = Case::new("decibels-refused");
    let definitions = level_definitions();
    let level = typed_level();
    let decibels = literal(&quantity(3.0, "dB"));
    let two = literal(&json!({"type": "number", "value": 2}));
    let at_most = |left: &Value, right: &Value| json!({"kind": "compare", "operator": "lessThanOrEquals", "left": left, "right": right});
    let binary = |kind: &str, left: &Value, right: &Value| {
        at_most(
            &json!({"kind": kind, "left": left, "right": right}),
            &decibels,
        )
    };
    for (requirement, expected) in [
        // The property is declared a plain number.
        (
            compared(
                "lessThanOrEquals",
                "ex:sound-level-number",
                &quantity(53.0, "dB"),
            ),
            "which differ",
        ),
        (at_most(&level, &two), "which differ"),
        (
            at_most(&level, &literal(&quantity(53.0, "%"))),
            "which differ",
        ),
        (
            at_most(&level, &literal(&quantity(53.0, "Pa"))),
            "which differ",
        ),
        (binary("add", &level, &decibels), "is logarithmic"),
        (binary("subtract", &level, &decibels), "is logarithmic"),
        (binary("multiply", &level, &two), "is logarithmic"),
        (binary("divide", &level, &two), "is logarithmic"),
        (
            at_most(&json!({"kind": "negate", "operand": level}), &decibels),
            "is logarithmic",
        ),
        (
            at_most(
                &json!({"kind": "aggregate", "function": "average",
                        "over": {"kind": "selector", "selector": {"kind": "all"}},
                        "value": level}),
                &decibels,
            ),
            "is logarithmic",
        ),
        (
            at_most(&level, &literal(&quantity(53.0, "dB(A)"))),
            "is a frequency weighting",
        ),
        (
            at_most(&level, &literal(&quantity(53.0, "dB/m"))),
            "only a whole unit",
        ),
    ] {
        let output = case.validate(&definitions, &[expression_rule("refused", &requirement)]);
        assert_eq!(output.status.code(), Some(1), "{requirement}");
        assert!(stderr(&output).contains(expected), "{}", stderr(&output));
    }
}

/// A wall 4.0 m long, 0.2 m thick and 2.8 m high beside a room of 4.0 m by
/// 3.0 m, 2.6 m high.
fn wall_beside_a_room() -> String {
    "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
     FILE_NAME('m','2026-12-08T00:00:00',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\n\
     ENDSEC;\nDATA;\n\
     #1=IFCCARTESIANPOINT((0.,0.,0.));\n#2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
     #3=IFCLOCALPLACEMENT($,#2);\n#4=IFCDIRECTION((0.,0.,1.));\n\
     #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
     #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n#7=IFCUNITASSIGNMENT((#6));\n\
     #9=IFCPROJECT('0000000000000000000009',$,'Example',$,$,$,$,(#5),#7);\n\
     #100=IFCCARTESIANPOINT((2.0,0.0));\n#101=IFCAXIS2PLACEMENT2D(#100,$);\n\
     #102=IFCRECTANGLEPROFILEDEF(.AREA.,$,#101,4.0,0.2);\n\
     #103=IFCEXTRUDEDAREASOLID(#102,#2,#4,2.8);\n\
     #104=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#103));\n\
     #105=IFCPRODUCTDEFINITIONSHAPE($,$,(#104));\n\
     #106=IFCWALL('0000000000000000000106',$,'Wall',$,$,#3,#105,$,$);\n\
     #110=IFCCARTESIANPOINT((2.0,1.6));\n#111=IFCAXIS2PLACEMENT2D(#110,$);\n\
     #112=IFCRECTANGLEPROFILEDEF(.AREA.,$,#111,4.0,3.0);\n\
     #113=IFCEXTRUDEDAREASOLID(#112,#2,#4,2.6);\n\
     #114=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#113));\n\
     #115=IFCPRODUCTDEFINITIONSHAPE($,$,(#114));\n\
     #116=IFCSPACE('0000000000000000000116',$,'Room',$,$,#3,#115,$,.ELEMENT.,.SPACE.,$);\n\
     ENDSEC;\nEND-ISO-10303-21;\n"
        .to_owned()
}

/// #501: a wall has no clear height, whatever limit its own height would
/// meet or miss; its room's is judged, and the wall's own extent is.
#[test]
fn a_measured_value_is_not_evaluated_on_an_object_it_is_not_defined_for() {
    let case = Case::new("domain");
    let at_least = |name: &str, metres: f64| {
        json!({"kind": "compare", "operator": "greaterThanOrEquals",
               "left": {"kind": "property", "propertySet": "axioval:measured", "property": name},
               "right": {"kind": "literal",
                         "value": {"type": "quantity", "value": metres, "unit": "m"}}})
    };
    let rules = [
        expression_rule("low", &at_least("clear_height", 2.7)),
        expression_rule("high", &at_least("clear_height", 3.0)),
        expression_rule("own-height", &at_least("extent_z", 2.7)),
    ];
    let check = |class: &str| {
        let definitions = definitions(class, &[], &requirement());
        case.check_with(&wall_beside_a_room(), &definitions, &rules, &["--geometry"])
    };
    let wall = check("IfcWall");
    assert_eq!(
        statuses(&wall),
        ["not_evaluated", "not_evaluated", "passed"],
        "{}",
        stderr(&wall)
    );
    for outcome in report(&wall)["not_evaluated"].as_array().unwrap() {
        assert_eq!(outcome["reason"], "invalid_declaration", "{outcome:#}");
        let why = outcome["message"].as_str().unwrap();
        assert!(
            why.contains("`clear_height`")
                && why.contains("defined for spaces only")
                && why.contains("of kind `IFCWALL`"),
            "{why}"
        );
    }
    let room = check("IfcSpace");
    assert_eq!(
        statuses(&room),
        ["failed", "failed", "failed"],
        "{}",
        stderr(&room)
    );
}
