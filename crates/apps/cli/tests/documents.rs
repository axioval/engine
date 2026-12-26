//! `axioval check` of rules over the documents and approvals objects refer to
//! (#593) end to end through the real binary, over IFC2X3, IFC4 and IFC4X3.
#![allow(missing_docs)]

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use axioval::ifc::{IFC2X3_TYPE_SYSTEM, IFC4_TYPE_SYSTEM, IFC4X3_TYPE_SYSTEM};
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

/// Every door of `model` checked against `requirement`: the report.
fn check(name: &str, model: &str, requirement: &Value) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    let systems = [IFC2X3_TYPE_SYSTEM, IFC4_TYPE_SYSTEM, IFC4X3_TYPE_SYSTEM];
    definitions["objectTypes"]["axioval:example.ifc.door"] = json!({
        "id": "axioval:example.ifc.door",
        "name": {"default": "IfcDoor", "translations": {}},
        "externalNames": systems.map(|system| json!({"typeSystem": system, "name": "IfcDoor"})),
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
    rule["parameters"] = json!({"requirement": {"type": "expression", "value": requirement}});
    rule["applicability"]["groups"]["walls"]["selector"] = json!({
        "kind": "entityType", "objectType": "axioval:example.ifc.door", "includeSubtypes": true});
    std::fs::write(dir.join("definitions.json"), definitions.to_string()).unwrap();
    std::fs::write(dir.join("ruleset.json"), ruleset.to_string()).unwrap();
    std::fs::write(dir.join("model.ifc"), model).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .current_dir(&dir)
        .args(["check", "--model", "model.ifc"])
        .args(["--definitions", "definitions.json"])
        .args(["--ruleset", "ruleset.json", "--report", "result.json"])
        .output()
        .unwrap();
    let text = std::fs::read_to_string(dir.join("result.json"))
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let result: Value = serde_json::from_str(&text).unwrap();
    result["report"].clone()
}

fn objects(report: &Value, list: &str) -> Vec<String> {
    let mut found: Vec<String> = report[list]
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| item["object_id"]["local_id"].as_str().unwrap().to_owned())
        .collect();
    found.sort();
    found
}

/// A model of `release` with doors #10 to #15, the last two of type #30:
///
/// - #10 refers to nothing;
/// - #11 to certificate `Z-1`, valid until 2030-06-30;
/// - #12 to certificate `Z-2`, valid until 2024-12-31, through a reference
///   stating where it lies;
/// - #13 to a reference naming no document's information;
/// - #14 to nothing itself, its type to `Z-1` and to approval `A-7`;
/// - #15 to `Z-1` itself, too.
fn model(release: &str) -> String {
    let old = release == "IFC2X3";
    let mut data = String::from("#1=IFCPROJECT('0000000000000000000001',@OH@,'P',$,$,$,$,$,$);\n");
    for door in 10..16 {
        let (predefined, rest) = if old { ("", "") } else { (",.DOOR.", ",$,$") };
        writeln!(
            data,
            "#{door}=IFCDOOR('{door:022}',@OH@,'D{door}',$,$,$,$,$,$,${predefined}{rest});"
        )
        .unwrap();
    }
    if old {
        data.push_str(
            "#30=IFCDOORSTYLE('0000000000000000000030',@OH@,'T',$,$,$,$,$,.SINGLE_SWING_LEFT.,.WOOD.,.F.,.F.);\n\
             #90=IFCCALENDARDATE(30,6,2030);\n\
             #91=IFCCALENDARDATE(31,12,2024);\n\
             #92=IFCDOCUMENTELECTRONICFORMAT('.pdf','application','pdf');\n\
             #40=IFCDOCUMENTINFORMATION('Z-1','Certificate',$,(#43),$,$,$,'B',$,$,$,$,#92,$,#90,$,.FINAL.);\n\
             #41=IFCDOCUMENTINFORMATION('Z-2','Certificate',$,(#42),$,$,$,$,$,$,$,$,$,$,#91,$,$);\n\
             #42=IFCDOCUMENTREFERENCE('https://example.org/z2.pdf',$,$);\n\
             #43=IFCDOCUMENTREFERENCE('https://example.org/z1.pdf',$,$);\n\
             #44=IFCDOCUMENTREFERENCE($,'M-1','Manual');\n\
             #93=IFCLOCALTIME(10,$,$,$,$);\n\
             #94=IFCDATEANDTIME(#95,#93);\n\
             #95=IFCCALENDARDATE(1,3,2023);\n\
             #50=IFCAPPROVAL('Type approval',#94,'approved',$,$,$,'A-7');\n",
        );
    } else {
        data.push_str(
            "#30=IFCDOORTYPE('0000000000000000000030',@OH@,'T',$,$,$,$,$,$,.DOOR.,.SINGLE_SWING_LEFT.,$,$);\n\
             #40=IFCDOCUMENTINFORMATION('Z-1','Certificate',$,'https://example.org/z1.pdf',$,$,$,'B',$,$,$,$,'application/pdf',$,'2030-06-30',$,.FINAL.);\n\
             #41=IFCDOCUMENTINFORMATION('Z-2','Certificate',$,$,$,$,$,$,$,$,$,$,$,$,'2024-12-31',$,$);\n\
             #42=IFCDOCUMENTREFERENCE('https://example.org/z2.pdf',$,$,$,#41);\n\
             #44=IFCDOCUMENTREFERENCE($,'M-1','Manual',$,$);\n\
             #50=IFCAPPROVAL('A-7','Type approval',$,'2023-03-01T10:00:00','approved',$,$,$,$);\n",
        );
    }
    for (id, objects, target) in [
        (60, "#11,#15", 40),
        (61, "#12", 42),
        (62, "#13", 44),
        (63, "#30", 40),
    ] {
        writeln!(
            data,
            "#{id}=IFCRELASSOCIATESDOCUMENT('{id:022}',@OH@,$,$,({objects}),#{target});"
        )
        .unwrap();
    }
    data.push_str(
        "#64=IFCRELASSOCIATESAPPROVAL('0000000000000000000064',@OH@,$,$,(#30),#50);\n\
         #65=IFCRELDEFINESBYTYPE('0000000000000000000065',@OH@,$,$,(#14,#15),#30);\n",
    );
    let history = if old {
        data.push_str(
            "#2=IFCPERSON($,'X',$,$,$,$,$,$);\n#3=IFCORGANIZATION($,'O',$,$,$);\n\
             #4=IFCPERSONANDORGANIZATION(#2,#3,$);\n#5=IFCAPPLICATION(#3,'1','A','a');\n\
             #6=IFCOWNERHISTORY(#4,#5,$,.ADDED.,$,$,$,0);\n",
        );
        "#6"
    } else {
        "$"
    };
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('{release}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        data.replace("@OH@", history)
    )
}

const RELEASES: [&str; 3] = ["IFC2X3", "IFC4", "IFC4X3_ADD2"];

fn field(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "axioval:member", "property": name})
}

fn text(value: &str) -> Value {
    json!({"kind": "literal", "value": {"type": "string", "value": value}})
}

fn compare(operator: &str, left: &Value, right: &Value) -> Value {
    json!({"kind": "compare", "operator": operator, "left": left, "right": right})
}

/// Whether any member of `list` has `value`.
fn any(list: &str, value: &Value) -> Value {
    json!({"kind": "aggregate", "function": "any",
           "over": {"kind": "measured", "name": list}, "value": value})
}

fn both(left: &Value, right: &Value) -> Value {
    json!({"kind": "and", "operands": [left, right]})
}

/// A certificate still valid on a day the rule states. One without an end is
/// no proof.
#[test]
fn a_door_needs_a_certificate_valid_on_the_day_stated() {
    let valid = both(
        &compare("like", &field("identification"), &text("Z-*")),
        &compare(
            "greaterThanOrEquals",
            &field("valid_until"),
            &json!({"kind": "literal", "value": {"type": "date", "value": "2026-01-01"}}),
        ),
    );
    for release in RELEASES {
        let name = format!("documents-valid-{release}");
        let report = check(&name, &model(release), &any("documents", &valid));
        assert_eq!(report["not_evaluated"], json!([]), "{release}: {report:#}");
        // None at all, one that expired, and a manual; the type's is valid.
        assert_eq!(
            objects(&report, "findings"),
            ["#10", "#12", "#13"],
            "{release}"
        );
    }
}

#[test]
fn an_approval_of_the_type_is_the_doors_too() {
    let approved = both(
        &compare("equals", &field("status"), &text("approved")),
        &both(
            &compare(
                "equals",
                &field("approved_on"),
                &json!({"kind": "literal", "value": {"type": "date", "value": "2023-03-01"}}),
            ),
            &both(
                &compare("equals", &field("identification"), &text("A-7")),
                &field("from_type"),
            ),
        ),
    );
    for release in RELEASES {
        let name = format!("documents-approval-{release}");
        let report = check(&name, &model(release), &any("approvals", &approved));
        assert_eq!(report["not_evaluated"], json!([]), "{release}: {report:#}");
        assert_eq!(
            objects(&report, "findings"),
            ["#10", "#11", "#12", "#13"],
            "{release}"
        );
    }
}

#[test]
fn every_document_says_where_it_lies() {
    let located = json!({"kind": "or", "operands": [
        compare("equals", &json!({"kind": "aggregate", "function": "count",
            "over": {"kind": "measured", "name": "documents"}}),
            &json!({"kind": "literal", "value": {"type": "integer", "value": 0}})),
        {"kind": "aggregate", "function": "all",
         "over": {"kind": "measured", "name": "documents"},
         "value": {"kind": "isDefined", "operand": field("location")}},
    ]});
    // One stated by the door and its type is one document, the door's.
    let own = compare(
        "equals",
        &json!({"kind": "aggregate", "function": "count",
            "over": {"kind": "measured", "name": "documents"}}),
        &json!({"kind": "aggregate", "function": "sum",
            "over": {"kind": "measured", "name": "documents"},
            "value": {"kind": "if", "branches": [{
                "when": {"kind": "not", "operand": field("from_type")},
                "then": {"kind": "literal", "value": {"type": "integer", "value": 1}}}],
                "else": {"kind": "literal", "value": {"type": "integer", "value": 0}}}}),
    );
    for release in RELEASES {
        let name = format!("documents-located-{release}");
        let report = check(&name, &model(release), &located);
        assert_eq!(report["not_evaluated"], json!([]), "{release}: {report:#}");
        assert_eq!(objects(&report, "findings"), ["#13"], "{release}");
        let report = check(&name, &model(release), &own);
        assert_eq!(
            objects(&report, "findings"),
            ["#14"],
            "{release}: {report:#}"
        );
        // What describes a document is read through the reference to it.
        let described = any(
            "documents",
            &both(
                &compare("equals", &field("name"), &text("Certificate")),
                &both(
                    &compare("equals", &field("revision"), &text("B")),
                    &both(
                        &compare("equals", &field("format"), &text("application/pdf")),
                        &compare("equals", &field("status"), &text("FINAL")),
                    ),
                ),
            ),
        );
        let report = check(&name, &model(release), &described);
        assert_eq!(
            objects(&report, "findings"),
            ["#10", "#12", "#13"],
            "{release}: {report:#}"
        );
    }
}

/// A date that is none refuses the date alone, a document that is none the
/// objects referring to it, and an association without a target every object.
#[test]
fn what_is_malformed_leaves_open_what_it_concerns() {
    let valid = any(
        "documents",
        &json!({"kind": "isDefined", "operand": field("valid_until")}),
    );
    let named = any(
        "documents",
        &json!({"kind": "isDefined", "operand": field("name")}),
    );
    let sound = model("IFC4");

    let dated = sound.replace("'2030-06-30'", "'30.06.2030'");
    let report = check("documents-bad-date", &dated, &valid);
    assert_eq!(
        objects(&report, "not_evaluated"),
        ["#11", "#14", "#15"],
        "{report:#}"
    );
    let why = report["not_evaluated"][0]["message"].to_string();
    assert!(why.contains("30.06.2030"), "{why}");
    let report = check("documents-bad-date", &dated, &named);
    assert_eq!(report["not_evaluated"], json!([]), "{report:#}");

    let foreign = sound.replace("(#13),#44)", "(#13),#1)");
    let report = check("documents-foreign", &foreign, &named);
    assert_eq!(objects(&report, "not_evaluated"), ["#13"], "{report:#}");
    assert_eq!(objects(&report, "findings"), ["#10"], "{report:#}");

    let untargeted = sound.replace("(#13),#44)", "(#13),$)");
    let report = check("documents-untargeted", &untargeted, &named);
    assert_eq!(objects(&report, "not_evaluated").len(), 6, "{report:#}");
}
