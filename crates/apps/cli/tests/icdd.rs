//! `--icdd`, `axioval icdd read` and the `icdd` export profile end to end:
//! the real binary over real packages and IFC.
#![allow(missing_docs)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use axioval::icdd::{
    Container, EVIDENCE_LINKS, GLOBAL_ID_FIELD, Identifier, LinkElement, Place, RELATED_LINKS,
    RESULT_FILE, RULE_LINKS, SCOPE_LINKS, TOPIC_LINKS,
};
use axioval::ifc::IFC4_TYPE_SYSTEM;
use serde_json::{Value, json};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/schema-v0.1.0"
);

/// Walls `#1`, with a `Reference`, and `#2` without; the `GlobalId`s end in
/// `mark`.
fn ifc(mark: &str, name: &str) -> String {
    let id = |n: u8| format!("00000000000000000000{mark}{n}");
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCWALL('{}',$,$,$,$,$,$,$,$);\n\
         #2=IFCWALL('{}',$,'{name}',$,$,$,$,$,$);\n\
         #4=IFCPROPERTYSINGLEVALUE('Reference',$,IFCIDENTIFIER('W-1'),$);\n\
         #5=IFCPROPERTYSET('{}',$,'Pset_WallCommon',$,(#4));\n\
         #6=IFCRELDEFINESBYPROPERTIES('{}',$,$,$,(#1),#5);\n\
         ENDSEC;\nEND-ISO-10303-21;\n",
        id(1),
        id(2),
        id(5),
        id(6)
    )
}

struct Case(PathBuf);

impl Case {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("icdd-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = std::fs::read_to_string(format!("{FIXTURES}/definitions.json")).unwrap();
        let mut definitions: Value = serde_json::from_str(&text).unwrap();
        for (section, id, name) in [
            ("objectTypes", "axioval:example.ifc.wall", "IfcWall"),
            ("properties", "axioval:example.ifc.reference", "Reference"),
            (
                "propertySets",
                "axioval:example.ifc.pset-wall-common",
                "Pset_WallCommon",
            ),
        ] {
            definitions[section][id]["externalNames"]
                .as_array_mut()
                .unwrap()
                .push(json!({"typeSystem": IFC4_TYPE_SYSTEM, "name": name}));
        }
        let case = Self(dir);
        case.write("definitions.json", definitions.to_string().as_bytes());
        case
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.0.join(name), bytes).unwrap();
    }

    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0.join(name)).unwrap()
    }

    fn has(&self, name: &str) -> bool {
        self.0.join(name).exists()
    }

    fn container(&self, name: &str) -> Container {
        Container::read(&self.read(name)).unwrap()
    }

    /// Runs the binary in the case's directory; asserts its exit status.
    fn run(&self, status: i32, args: &[&str]) -> Output {
        let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&self.0)
            .env("SOURCE_DATE_EPOCH", "1790416800")
            .args(args)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(status), "{args:?}: {stderr}");
        output
    }

    fn check(&self, status: i32, extra: &[&str]) -> Output {
        let ruleset = format!("{FIXTURES}/ruleset.json");
        let mut args = vec!["check", "--definitions", "definitions.json"];
        args.extend(["--ruleset", &ruleset]);
        args.extend(extra);
        self.run(status, &args)
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The elements the links of the set `name` lead to: the document's path
/// and the identifier.
fn targets(container: &Container, name: &str) -> Vec<(String, Option<String>)> {
    let shown = |element: &LinkElement| {
        let identifier = element.identifier.as_ref().map(|identifier| {
            let Identifier::Text { value, field } = identifier else {
                panic!("{identifier:?}")
            };
            format!("{}={value}", field.as_deref().unwrap_or_default())
        });
        let document = &container.documents[element.document];
        (document.location().to_owned(), identifier)
    };
    container
        .linksets
        .iter()
        .filter(|set| set.filename.starts_with(name))
        .flat_map(|set| &set.links)
        .flat_map(|link| link.to.iter().map(shown))
        .collect()
}

#[test]
fn a_check_reads_back_from_its_container_and_its_finding_names_the_wall() {
    let case = Case::new("check");
    case.write("model.ifc", ifc("0", "Prüfwand").as_bytes());
    let args = [
        "--model",
        "model.ifc",
        "--report",
        "r.json",
        "--bcf",
        "r.bcfzip",
        "--icdd",
        "r.icdd",
        "--html",
        "r.html",
        "--xlsx",
        "r.xlsx",
    ];
    let output = case.check(3, &args);
    assert!(!text(&output.stderr).contains("warning"));

    let container = case.container("r.icdd");
    assert!(container.foreign.is_empty(), "{:?}", container.foreign);
    assert_eq!(container.publisher.as_deref(), Some("axioval"));
    assert_eq!(container.created.as_deref(), Some("2026-09-26T10:00:00Z"));
    // Everything as written beside it, and the model as checked.
    for (stored, written) in [
        (RESULT_FILE, "r.json"),
        ("issues.bcf", "r.bcfzip"),
        ("models/model.ifc", "model.ifc"),
        ("report.html", "r.html"),
        ("report.xlsx", "r.xlsx"),
    ] {
        let document = container
            .document(stored)
            .unwrap_or_else(|| panic!("{stored}"));
        assert_eq!(document.bytes().unwrap(), case.read(written), "{stored}");
    }

    let result: Value = serde_json::from_slice(&case.read("r.json")).unwrap();
    let findings = result["report"]["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    let id = findings[0]["id"].as_str().unwrap();
    let wall = |field: &str, value: &str| {
        let element = Some(format!("{field}={value}"));
        [("models/model.ifc".to_owned(), element)]
    };
    let global_id = "0000000000000000000002";
    assert_eq!(
        targets(&container, SCOPE_LINKS),
        wall(GLOBAL_ID_FIELD, global_id)
    );
    // The adapter's locators name the wall the evidence was read from, or
    // here was missing on.
    assert_eq!(
        targets(&container, EVIDENCE_LINKS),
        wall(GLOBAL_ID_FIELD, global_id)
    );
    assert!(targets(&container, RELATED_LINKS).is_empty());
    assert_eq!(
        targets(&container, TOPIC_LINKS),
        [("issues.bcf".to_owned(), Some(format!("Guid={id}")))]
    );
    // The topic is in the archive, and the rule in the ruleset.
    let topics = openbim_bcf::read_path(case.0.join("r.bcfzip")).unwrap();
    assert!(
        topics
            .topics()
            .any(|topic| topic.topic.guid.as_deref() == Some(id))
    );
    let rules = targets(&container, RULE_LINKS);
    let rule = findings[0]["rule_id"].as_str().unwrap();
    assert_eq!(rules[0].1.as_deref(), Some(format!("id={rule}").as_str()));
    let ruleset = container.document(&rules[0].0).unwrap().bytes().unwrap();
    assert!(text(ruleset).contains(rule));

    // Read back by the program: the same bytes, the same summary.
    let read = case.run(0, &["icdd", "read", "r.icdd", "--result", "back.json"]);
    assert_eq!(case.read("back.json"), case.read("r.json"));
    assert!(text(&read.stdout).contains("nothing in it was left unread"));
    let of = |file: &str| {
        let output = case.run(0, &["report", file, "--json"]);
        text(&output.stdout).replace(file, "RESULT")
    };
    assert_eq!(of("r.icdd"), of("r.json"));
    case.run(
        0,
        &[
            "decide",
            "r.icdd",
            "--decisions",
            "d.json",
            "--finding",
            id,
            "--status",
            "accepted",
            "--author",
            "me",
        ],
    );
}

#[test]
fn the_same_check_writes_the_same_container() {
    let case = Case::new("deterministic");
    case.write("model.ifc", ifc("0", "w").as_bytes());
    for name in ["a.icdd", "b.icdd"] {
        case.check(3, &["--model", "model.ifc", "--icdd", name]);
    }
    assert_eq!(case.read("a.icdd"), case.read("b.icdd"));
}

#[test]
fn each_of_several_models_holds_its_own_walls() {
    let case = Case::new("models");
    case.write("a.ifc", ifc("0", "w").as_bytes());
    case.write("b.ifc", ifc("1", "w").as_bytes());
    case.check(
        3,
        &["--model", "a.ifc", "--model", "b.ifc", "--icdd", "r.icdd"],
    );
    let mut scope = targets(&case.container("r.icdd"), SCOPE_LINKS);
    scope.sort();
    let wall = |file: &str, id: &str| {
        (
            format!("models/{file}"),
            Some(format!("{GLOBAL_ID_FIELD}={id}")),
        )
    };
    assert_eq!(
        scope,
        [
            wall("a.ifc", "0000000000000000000002"),
            wall("b.ifc", "0000000000000000000012")
        ]
    );
}

#[test]
fn a_wall_without_a_global_id_is_said_to_be_linked_to_its_model_alone() {
    let case = Case::new("unlinked");
    case.write(
        "model.ifc",
        ifc("0", "w")
            .replace("'0000000000000000000002'", "''")
            .as_bytes(),
    );
    let output = case.check(3, &["--model", "model.ifc", "--icdd", "r.icdd"]);
    assert!(text(&output.stderr).contains("links their findings to the model alone"));
    assert_eq!(
        targets(&case.container("r.icdd"), SCOPE_LINKS),
        [("models/model.ifc".to_owned(), None)]
    );
}

#[test]
fn a_comparison_holds_both_revisions() {
    let case = Case::new("compare");
    std::fs::create_dir_all(case.0.join("old")).unwrap();
    case.write("old/m.ifc", ifc("0", "w").as_bytes());
    case.write("m.ifc", ifc("0", "w").replace("W-1", "W-9").as_bytes());
    let args = [
        "compare",
        "--base",
        "old/m.ifc",
        "--revised",
        "m.ifc",
        "--property",
        "Pset_WallCommon.Reference",
        "--icdd",
        "c.icdd",
    ];
    case.run(3, &args);
    let container = case.container("c.icdd");
    assert_eq!(
        container
            .document("models/base/m.ifc")
            .unwrap()
            .bytes()
            .unwrap(),
        case.read("old/m.ifc")
    );
    assert_eq!(
        container
            .document("models/revised/m.ifc")
            .unwrap()
            .bytes()
            .unwrap(),
        case.read("m.ifc")
    );
    assert!(!targets(&container, SCOPE_LINKS).is_empty());
}

#[test]
fn copies_of_the_ontologies_are_checked_and_taken_along() {
    let case = Case::new("ontologies");
    case.write("model.ifc", ifc("0", "w").as_bytes());
    std::fs::create_dir_all(case.0.join("iso")).unwrap();
    // Invented files, declaring the ontologies and nothing else.
    let ontology = |name: &str| {
        format!(
            r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
            xmlns:owl="http://www.w3.org/2002/07/owl#"><owl:Ontology
            rdf:about="https://standards.iso.org/iso/21597/-1/ed-1/en/{name}"/></rdf:RDF>"#
        )
    };
    let args = [
        "--model",
        "model.ifc",
        "--icdd",
        "r.icdd",
        "--icdd-ontologies",
        "iso",
    ];
    case.write("iso/Container.rdf", ontology("Container").as_bytes());
    case.check(1, &args);
    case.write("iso/Linkset.rdf", ontology("Container").as_bytes());
    let output = case.check(1, &args);
    assert!(text(&output.stderr).contains("Linkset.rdf: it is not the ontology"));
    assert!(!case.has("r.icdd"));
    case.write("iso/Linkset.rdf", ontology("Linkset").as_bytes());
    case.check(3, &args);
    let container = case.container("r.icdd");
    assert_eq!(container.ontologies.len(), 2);
    assert!(container.foreign.is_empty());
}

#[test]
fn container_options_need_a_container_and_topic_options_take_either_output() {
    let case = Case::new("usage");
    case.write("model.ifc", ifc("0", "w").as_bytes());
    case.check(2, &["--model", "model.ifc", "--icdd-publisher", "x"]);
    case.check(2, &["--model", "model.ifc", "--icdd-ontologies", "x"]);
    let args = [
        "--model",
        "model.ifc",
        "--icdd",
        "r.icdd",
        "--icdd-publisher",
        "Büro & Söhne",
        "--bcf-date",
        "2026-01-02T03:04:05Z",
    ];
    case.check(3, &args);
    let container = case.container("r.icdd");
    assert_eq!(container.publisher.as_deref(), Some("Büro & Söhne"));
    assert_eq!(container.created.as_deref(), Some("2026-01-02T03:04:05Z"));
    // A date the standard cannot state refuses the container alone (#581).
    let args = [
        "--model",
        "model.ifc",
        "--icdd",
        "x.icdd",
        "--report",
        "x.json",
        "--bcf-date",
        "today",
    ];
    case.check(1, &args);
    assert!(!case.has("x.icdd") && case.has("x.json"));
}

#[test]
fn foreign_content_is_listed_and_a_changed_container_is_refused() {
    let case = Case::new("foreign");
    case.write("model.ifc", ifc("0", "w").as_bytes());
    case.check(3, &["--model", "model.ifc", "--icdd", "r.icdd"]);
    let rebuilt = |edit: &dyn Fn(&str, Vec<u8>) -> Vec<u8>, extra: Option<&str>| {
        use std::io::{Cursor, Read as _, Write as _};
        let mut read = zip::ZipArchive::new(Cursor::new(case.read("r.icdd"))).unwrap();
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for index in 0..read.len() {
            let mut file = read.by_index(index).unwrap();
            let name = text(file.name_raw());
            if name.ends_with('/') {
                continue;
            }
            let mut content = Vec::new();
            file.read_to_end(&mut content).unwrap();
            writer.start_file(&*name, options).unwrap();
            writer.write_all(&edit(&name, content)).unwrap();
        }
        if let Some(name) = extra {
            writer.start_file(name, options).unwrap();
        }
        writer.finish().unwrap().into_inner()
    };
    case.write(
        "f.icdd",
        &rebuilt(&|_, content| content, Some("Payload documents/x.pdf")),
    );
    let read = case.run(4, &["icdd", "read", "f.icdd"]);
    assert!(text(&read.stdout).contains("Payload documents/x.pdf: the index does not list it"));
    let summary = case.run(0, &["report", "f.icdd"]);
    assert!(text(&summary.stderr).contains("1 thing(s) that were not understood"));

    let changed = |name: &str, content: Vec<u8>| {
        if name.ends_with(RESULT_FILE) {
            text(&content)
                .replace("\"findings\"", "\"Findings\"")
                .into_bytes()
        } else {
            content
        }
    };
    case.write("t:icdd", &rebuilt(&changed, None));
    for args in [&["icdd", "read", "t:icdd"][..], &["report", "t:icdd"][..]] {
        let output = case.run(1, args);
        assert!(text(&output.stderr).contains("does not match its checksum"));
    }
}

#[test]
fn the_icdd_profile_exports_packages_without_a_loss() {
    let case = Case::new("profile");
    let ruleset = format!("{FIXTURES}/ruleset.json");
    let args = [
        "export",
        "--profile",
        "icdd",
        "--definitions",
        "definitions.json",
        "--ruleset",
        &ruleset,
        "--out",
        "rules.icdd",
    ];
    let output = case.run(0, &args);
    assert_eq!(text(&output.stderr), "");
    let container = case.container("rules.icdd");
    assert_eq!(container.documents.len(), 2);
    assert_eq!(container.linksets.len(), 1);
    // The packages in it check as the ones exported.
    case.write("model.ifc", ifc("0", "w").as_bytes());
    for document in &container.documents {
        let Place::Internal { filename, bytes } = &document.place else {
            panic!("{document:?}")
        };
        let name = if filename.contains(".ruleset.") {
            "ruleset-out.json"
        } else {
            "definitions-out.json"
        };
        case.write(name, bytes);
    }
    let exported = case.run(
        3,
        &[
            "check",
            "--model",
            "model.ifc",
            "--definitions",
            "definitions-out.json",
            "--ruleset",
            "ruleset-out.json",
        ],
    );
    assert_eq!(
        exported.stdout,
        case.check(3, &["--model", "model.ifc"]).stdout
    );
    // A container without a check result says so.
    let output = case.run(1, &["report", "rules.icdd"]);
    assert!(text(&output.stderr).contains("holds no axioval-result.json"));
}
