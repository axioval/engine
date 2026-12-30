//! Small IFC models drawn from boxes, and one rule on them checked through the
//! real binary: what the end-to-end tests of the measured values share.
#![allow(dead_code)] // Each test takes what it needs.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use axioval::ifc::{IFC2X3_TYPE_SYSTEM, IFC4_TYPE_SYSTEM, IFC4X3_TYPE_SYSTEM};
use serde_json::{Value, json};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/schema-v0.1.0"
);

fn read(file: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap()).unwrap()
}

fn in_every_release(name: &str) -> Value {
    [IFC2X3_TYPE_SYSTEM, IFC4_TYPE_SYSTEM, IFC4X3_TYPE_SYSTEM]
        .map(|system| json!({"typeSystem": system, "name": name}))
        .into()
}

fn text(value: &str) -> Value {
    json!({"default": value, "translations": {}})
}

/// A model in metres, turned and far from the origin, or one given whole.
pub struct Drawing {
    step: String,
    next: usize,
    /// Files beside the model, and the arguments that name them.
    beside: Vec<(String, String)>,
    arguments: Vec<String>,
}

/// Where a point of a drawing lies in the model.
pub fn in_the_model([x, y, z]: [f64; 3]) -> [f64; 3] {
    [
        0.8f64.mul_add(x, -0.6 * y) + 412_000.0,
        0.6f64.mul_add(x, 0.8 * y) + 5_653_000.0,
        z + 240.0,
    ]
}

impl Drawing {
    pub fn new() -> Self {
        Self {
            step: String::from(
                "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');\n\
                 FILE_NAME('m.ifc','2026-12-29T00:00:00',(''),(''),'','','');\n\
                 FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
                 #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
                 #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
                 #4=IFCDIRECTION((0.,0.,1.));\n\
                 #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
                 #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
                 #7=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
                 #8=IFCUNITASSIGNMENT((#6,#7));\n\
                 #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#8);\n\
                 #10=IFCCARTESIANPOINT((412000.,5653000.,240.));\n\
                 #11=IFCDIRECTION((0.8,0.6,0.));\n\
                 #12=IFCAXIS2PLACEMENT3D(#10,#4,#11);\n\
                 #13=IFCLOCALPLACEMENT($,#12);\n",
            ),
            next: 100,
            beside: Vec::new(),
            arguments: Vec::new(),
        }
    }

    /// A model given as its `data`, in the release `schema`.
    pub fn given(schema: &str, data: &str) -> Self {
        Self {
            step: format!(
                "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
                 FILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('{schema}'));\n\
                 ENDSEC;\nDATA;\n{data}"
            ),
            next: 100_000,
            beside: Vec::new(),
            arguments: Vec::new(),
        }
    }

    /// A file beside the model, named by `arguments`.
    pub fn with_file(&mut self, name: &str, contents: &str, arguments: &[&str]) {
        self.beside.push((name.to_owned(), contents.to_owned()));
        self.arguments
            .extend(arguments.iter().map(|argument| (*argument).to_owned()));
    }

    /// An element whose body is given by its corners and faces, wound so that
    /// they face outwards.
    pub fn meshed(
        &mut self,
        kind: &str,
        points: &[[f64; 3]],
        faces: &[[usize; 3]],
        tail: &str,
    ) -> usize {
        let base = self.next;
        let points: Vec<String> = points
            .iter()
            .map(|[x, y, z]| format!("({x:?},{y:?},{z:?})"))
            .collect();
        let faces: Vec<String> = faces
            .iter()
            .map(|[a, b, c]| format!("({},{},{})", a + 1, b + 1, c + 1))
            .collect();
        self.raw(&format!(
            "{{1}}=IFCCARTESIANPOINTLIST3D(({}));\n\
             {{2}}=IFCTRIANGULATEDFACESET({{1}},$,$,({}),$);\n\
             {{5}}=IFCSHAPEREPRESENTATION(#5,'Body','Tessellation',({{2}}));\n\
             {{6}}=IFCPRODUCTDEFINITIONSHAPE($,$,({{5}}));\n\
             {{0}}={kind}('{base:022}',$,'{base}',$,$,#13,{{6}},{tail});",
            points.join(","),
            faces.join(",")
        ))
    }

    /// Adds `lines`, in which `{0}`, `{1}` … stand for entities of their own,
    /// and names the first of them.
    pub fn raw(&mut self, lines: &str) -> usize {
        let base = self.next;
        self.next += 100;
        let mut lines = lines.to_owned();
        for own in (0..100).rev() {
            lines = lines.replace(&format!("{{{own}}}"), &format!("#{}", base + own));
        }
        writeln!(self.step, "{lines}").unwrap();
        base
    }

    /// An element of `kind` whose body is a box, `tail` its attributes after
    /// the tag.
    pub fn boxed(&mut self, kind: &str, [x, y, z]: [[f64; 2]; 3], tail: &str) -> usize {
        let base = self.next;
        let [cx, cy] = [x, y].map(|[a, b]| f64::midpoint(a, b));
        let (dx, dy, dz) = (x[1] - x[0], y[1] - y[0], z[1] - z[0]);
        self.raw(&format!(
            "{{1}}=IFCCARTESIANPOINT(({cx:?},{cy:?}));\n\
             {{2}}=IFCAXIS2PLACEMENT2D({{1}},$);\n\
             {{3}}=IFCRECTANGLEPROFILEDEF(.AREA.,$,{{2}},{dx:?},{dy:?});\n\
             {{7}}=IFCCARTESIANPOINT((0.,0.,{:?}));\n\
             {{8}}=IFCAXIS2PLACEMENT3D({{7}},$,$);\n\
             {{4}}=IFCEXTRUDEDAREASOLID({{3}},{{8}},#4,{dz:?});\n\
             {{5}}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',({{4}}));\n\
             {{6}}=IFCPRODUCTDEFINITIONSHAPE($,$,({{5}}));\n\
             {{0}}={kind}('{base:022}',$,'{base}',$,$,#13,{{6}},{tail});",
            z[0]
        ))
    }

    pub fn space(&mut self, x: [f64; 2], y: [f64; 2]) -> usize {
        self.boxed("IFCSPACE", [x, y, [0.0, 2.5]], "$,.ELEMENT.,.INTERNAL.,$")
    }

    /// A wall, a column, a slab and the like: anything with a tag and a
    /// predefined type.
    pub fn element(&mut self, kind: &str, at: [[f64; 2]; 3]) -> usize {
        self.boxed(kind, at, "$,$")
    }

    /// Says that `element` bounds `space`.
    pub fn bounds(&mut self, space: usize, element: usize) {
        self.raw(&format!(
            "{{0}}=IFCRELSPACEBOUNDARY('{:022}',$,$,$,#{space},#{element},$,.PHYSICAL.,.INTERNAL.);",
            self.next
        ));
    }

    /// Says that `whole` is made up of `parts`.
    pub fn holds(&mut self, whole: usize, parts: &[usize]) {
        let parts: Vec<String> = parts.iter().map(|part| format!("#{part}")).collect();
        self.raw(&format!(
            "{{0}}=IFCRELAGGREGATES('{:022}',$,$,$,#{whole},({}));",
            self.next,
            parts.join(",")
        ));
    }

    /// A selector of `sure`, and of `open` where nothing tells: its load is a
    /// word.
    pub fn maybe(&mut self, sure: usize, open: usize) -> Value {
        self.raw(&format!(
            "{{1}}=IFCPROPERTYSINGLEVALUE('Load',$,IFCLABEL('much'),$);\n\
         {{2}}=IFCPROPERTYSET('0000000000000000000pse',$,'Pset_Drawn',$,({{1}}));\n\
         {{0}}=IFCRELDEFINESBYPROPERTIES('0000000000000000000psr',$,$,$,(#{open}),{{2}});"
        ));
        json!({"kind": "anyOf", "operands": [drawn(&[sure]), {"kind": "allOf", "operands": [
        drawn(&[open]),
        {"kind": "property", "propertySet": "axioval:drawn.set", "property": "axioval:drawn.load",
         "operator": "greaterThan", "value": {"type": "number", "value": 5.0}}]}]})
    }

    /// A round bar or pipe of `kind` swept along `points`, `course` stating by
    /// index which of them lines and arcs run through.
    pub fn swept(
        &mut self,
        kind: &str,
        (points, course): (&[[f64; 3]], &str),
        radius: f64,
        tail: &str,
    ) -> usize {
        let base = self.next;
        let points: Vec<String> = points
            .iter()
            .map(|[x, y, z]| format!("({x:?},{y:?},{z:?})"))
            .collect();
        self.raw(&format!(
            "{{1}}=IFCCARTESIANPOINTLIST3D(({}));\n\
             {{2}}=IFCINDEXEDPOLYCURVE({{1}},({course}),.F.);\n\
             {{3}}=IFCSWEPTDISKSOLID({{2}},{radius:?},$,$,$);\n\
             {{5}}=IFCSHAPEREPRESENTATION(#5,'Body','AdvancedSweptSolid',({{3}}));\n\
             {{6}}=IFCPRODUCTDEFINITIONSHAPE($,$,({{5}}));\n\
             {{0}}={kind}('{base:022}',$,'{base}',$,$,#13,{{6}},{tail});",
            points.join(",")
        ))
    }

    pub fn door(&mut self, x: [f64; 2], y: [f64; 2]) -> usize {
        let width = (x[1] - x[0]).max(y[1] - y[0]);
        self.boxed(
            "IFCDOOR",
            [x, y, [0.0, 2.1]],
            &format!("$,2.1,{width:?},.DOOR.,.SINGLE_SWING_LEFT.,$"),
        )
    }

    fn file(&self) -> String {
        format!("{}ENDSEC;\nEND-ISO-10303-21;\n", self.step)
    }
}

/// An IFC class with its subtypes, as a selector.
pub fn of_class(class: &str) -> Value {
    json!({"kind": "entityType", "objectType": format!("axioval:drawn.{}", class.to_lowercase()),
           "includeSubtypes": true})
}

/// The elements drawn as `numbers`.
pub fn drawn(numbers: &[usize]) -> Value {
    let names: Vec<String> = numbers.iter().map(ToString::to_string).collect();
    json!({"kind": "property", "propertySet": "axioval:attributes",
        "property": "axioval:drawn.name", "operator": "oneOf",
        "value": {"type": "stringList", "value": names}})
}

pub fn measured(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "axioval:measured", "property": name})
}

pub fn member(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "axioval:member", "property": name})
}

pub fn metres(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m"}})
}

pub fn number(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "number", "value": value}})
}

pub fn compared(left: &Value, operator: &str, right: &Value) -> Value {
    json!({"kind": "compare", "operator": operator, "left": left, "right": right})
}

/// `value` of the members of `list` brought together.
pub fn over(list: &str, function: &str, value: &Value) -> Value {
    json!({"kind": "aggregate", "function": function,
        "over": {"kind": "measured", "name": list}, "value": value})
}

/// `then` where `when` holds, else `otherwise`.
pub fn chosen(when: &Value, then: &Value, otherwise: &Value) -> Value {
    json!({"kind": "if", "branches": [{"when": when, "then": then}], "else": otherwise})
}

pub fn truth(value: bool) -> Value {
    json!({"kind": "literal", "value": {"type": "boolean", "value": value}})
}

/// `requirement` with every argument that names classes, `=IfcWall,IfcSlab`,
/// naming a selector of these classes instead (`=@picked0`), and the
/// selectors; none where it names no class.
fn by_selectors(requirement: &Value) -> Option<(Value, Vec<(String, Value)>)> {
    let written = requirement.to_string();
    let mut selectors: Vec<(String, Value)> = Vec::new();
    let mut parts = written.split("=Ifc");
    let mut text = parts.next()?.to_owned();
    for part in parts {
        let end = part
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == ','))
            .unwrap_or(part.len());
        if part.starts_with("Rel") {
            // A step of a path.
            text.push_str("=Ifc");
            text.push_str(part);
            continue;
        }
        let classes: Vec<Value> = format!("Ifc{}", &part[..end])
            .split(',')
            .map(of_class)
            .collect();
        let name = format!("picked{}", selectors.len());
        text.push_str("=@");
        text.push_str(&name);
        text.push_str(&part[end..]);
        selectors.push((name, json!({"kind": "anyOf", "operands": classes})));
    }
    let requirement = serde_json::from_str(&text).ok()?;
    (!selectors.is_empty()).then_some((requirement, selectors))
}

/// The objects of `class` held against `requirement`, whose `@name` arguments
/// `selectors` state: `broken` for each finding and why for each left open.
///
/// A requirement that names classes of the format is held a second time with
/// selectors in their place, and has to come to the same (#696).
pub fn outcomes(
    name: &str,
    drawing: &Drawing,
    class: &str,
    requirement: &Value,
    selectors: &[(&str, Value)],
) -> Vec<String> {
    let found = held(name, drawing, class, requirement, selectors);
    if let Some((neutral, picked)) = by_selectors(requirement) {
        let picked = picked.iter().map(|(name, of)| (name.as_str(), of.clone()));
        let every: Vec<(&str, Value)> = selectors.iter().cloned().chain(picked).collect();
        let again = held(&format!("{name}-picked"), drawing, class, &neutral, &every);
        let broken = |found: &[String]| found.iter().filter(|one| *one == "broken").count();
        assert_eq!(
            (broken(&again), again.len()),
            (broken(&found), found.len()),
            "{name}: by selectors {again:#?}, by classes {found:#?}"
        );
    }
    found
}

fn held(
    name: &str,
    drawing: &Drawing,
    class: &str,
    requirement: &Value,
    selectors: &[(&str, Value)],
) -> Vec<String> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        // Test files run side by side and name their checks alike.
        .join(env!("CARGO_CRATE_NAME"))
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut definitions = read("definitions.json");
    let mut ruleset = read("ruleset.json");
    let shown = format!("{requirement}{}", json!(selectors));
    let mut classes: Vec<String> = vec![class.to_owned()];
    classes.extend(shown.split("axioval:drawn.").skip(1).map(|rest| {
        rest.chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect()
    }));
    classes.retain(|class| !["name", "load", "set"].contains(&class.as_str()));
    for class in classes {
        let id = format!("axioval:drawn.{}", class.to_lowercase());
        definitions["objectTypes"][&id] = json!({"id": id, "name": text(&class),
            "externalNames": in_every_release(&class),
            "citations": []});
    }
    definitions["properties"]["axioval:drawn.name"] = json!({
        "id": "axioval:drawn.name", "name": text("Name"), "valueKind": "string",
        "externalNames": in_every_release("Name"), "citations": []});
    definitions["properties"]["axioval:drawn.load"] = json!({
        "id": "axioval:drawn.load", "name": text("Load"), "valueKind": "number",
        "externalNames": in_every_release("Load"), "citations": []});
    definitions["propertySets"]["axioval:drawn.set"] = json!({
        "id": "axioval:drawn.set", "name": text("Drawn"),
        "externalNames": in_every_release("Pset_Drawn"), "citations": []});
    let mut parameters = json!({"requirement": {"id": "requirement", "name": text("requirement"),
        "kind": "expression", "required": true}});
    let mut stated = json!({"requirement": {"type": "expression", "value": requirement}});
    for (name, selector) in selectors {
        // Source kinds as words, or a selector.
        let kind = if selector.is_string() {
            "string"
        } else {
            "selector"
        };
        parameters[*name] = json!({"id": name, "name": text(name), "kind": kind,
            "required": true});
        stated[*name] = json!({"type": kind, "value": selector});
    }
    definitions["definitions"]["axioval:example.under-test"] = json!({
        "id": "axioval:example.under-test", "name": text("Under test"),
        "description": text("The capability under test."),
        "capability": "axioval:capability.expression",
        "parameters": parameters, "citations": [], "tags": []});
    ruleset["schemaVersion"] = json!("0.3.0");
    let rule = &mut ruleset["root"]["rules"][0];
    rule["id"] = json!("under-test");
    rule["definitionId"] = json!("axioval:example.under-test");
    rule["parameters"] = stated;
    rule["applicability"]["groups"]["walls"]["selector"] = of_class(class);
    std::fs::write(dir.join("definitions.json"), definitions.to_string()).unwrap();
    std::fs::write(dir.join("ruleset.json"), ruleset.to_string()).unwrap();
    std::fs::write(dir.join("model.ifc"), drawing.file()).unwrap();
    for (name, contents) in &drawing.beside {
        std::fs::write(dir.join(name), contents).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .current_dir(&dir)
        .args(["check", "--model", "model.ifc", "--geometry"])
        .args(["--definitions", "definitions.json"])
        .args(["--ruleset", "ruleset.json", "--report", "result.json"])
        .args(&drawing.arguments)
        .output()
        .unwrap();
    let report = std::fs::read_to_string(dir.join("result.json"))
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let result: Value = serde_json::from_str(&report).unwrap();
    let of = |key: &str| result["report"][key].as_array().unwrap().clone();
    let mut found = vec!["broken".to_owned(); of("findings").len()];
    found.extend(
        of("not_evaluated")
            .iter()
            .map(|item| item["message"].as_str().unwrap().to_owned()),
    );
    found
}
