//! A report as a container: its findings linked to IFC objects, its topics
//! and its rules.

use std::collections::BTreeMap;

use axioval_export::ExportProfile as _;
use axioval_icdd::{
    Container, ContainerDocument, Contents, EVIDENCE_LINKS, Export, GLOBAL_ID_FIELD, ID_FIELD,
    IcddProfile, LinkElement, RELATED_LINKS, RESULT_FILE, RULE_LINKS, SCOPE_LINKS, TOPIC_FIELD,
    TOPIC_LINKS, export, file_name,
};
use axioval_ir::{
    Evidence, ExternalId, Finding, Object, ObjectId, Project, Report, RuleId, Scope, Severity,
    SourceId,
};

const SCHEME: &str = "ifc-globalid";

fn source(document: &str) -> SourceId {
    SourceId::new("ifc-step", document).unwrap()
}

fn id(document: &str, local: &str) -> ObjectId {
    ObjectId::new(source(document), local).unwrap()
}

fn global(number: usize) -> String {
    format!("{number:0>22}")
}

/// Walls `#1`, `#10` and `#3` in `a.ifc`, `#3` without a `GlobalId`, and
/// `#1` in `b.ifc`.
fn project() -> Project {
    let object = |document: &str, local: &str, number: Option<usize>| {
        let object = Object::new(id(document, local), "IfcWall");
        match number {
            Some(number) => {
                object.with_external_id(ExternalId::new(SCHEME, global(number)).unwrap())
            }
            None => object,
        }
    };
    Project::new(vec![
        object("a.ifc", "#1", Some(1)),
        object("a.ifc", "#10", Some(10)),
        object("a.ifc", "#3", None),
        object("b.ifc", "#1", Some(21)),
    ])
    .unwrap()
}

fn finding(scope: impl Into<Scope>, message: &str) -> Finding {
    Finding::new(
        RuleId::new("pack/rule-1").unwrap(),
        scope,
        Severity::Error,
        message,
    )
}

fn exported(findings: Vec<Finding>) -> (Report, Export) {
    let report = Report {
        findings,
        ..Report::default()
    };
    let model = |name: &str| {
        let bytes = name.as_bytes().to_vec();
        let document = ContainerDocument::internal(format!("models/{name}"), "ifc", "x/y", bytes);
        (source(name), document)
    };
    let export = export(
        &report,
        &project(),
        Contents {
            publisher: "someone".into(),
            created: None,
            global_id_scheme: SCHEME.into(),
            result: serde_json::to_vec(&report).unwrap(),
            models: vec![model("a.ifc"), model("b.ifc")],
            issues: Some(ContainerDocument::internal("i.bcf", "bcf", "x/y", vec![1])),
            rulesets: vec![(
                "pack/".into(),
                ContainerDocument::internal("rules/pack.json", "json", "x/y", vec![2]),
            )],
            others: vec![],
            ontologies: BTreeMap::new(),
        },
    )
    .unwrap();
    (report, export)
}

/// Where each finding's link in the set `name` leads, by finding.
fn targets(container: &Container, name: &str) -> Vec<Vec<LinkElement>> {
    container
        .linksets
        .iter()
        .filter(|set| set.filename == format!("{name}.rdf"))
        .flat_map(|set| &set.links)
        .map(|link| link.to.clone())
        .collect()
}

const A: usize = 1;
const B: usize = 2;

fn wall(document: usize, number: usize) -> LinkElement {
    LinkElement::text(document, GLOBAL_ID_FIELD, global(number))
}

#[test]
fn each_finding_links_to_its_objects_topic_and_rule() {
    let about = finding(id("a.ifc", "#1"), "one")
        .with_related([id("b.ifc", "#1"), id("a.ifc", "#10")])
        .with_evidence([Evidence::exact(
            source("a.ifc"),
            "ifc:sha256:ab:attribute:#10:Name",
        )]);
    let (report, export) = exported(vec![about]);
    assert!(export.unlinked.is_empty());
    // What is written reads back, the report included.
    let container = Container::read(&export.container.to_bytes().unwrap()).unwrap();
    assert_eq!(container, export.container);
    let result = container.document(RESULT_FILE).unwrap().bytes().unwrap();
    assert_eq!(serde_json::from_slice::<Report>(result).unwrap(), report);

    let identity = axioval_ir::finding_ids(&report, &project(), SCHEME).unwrap()[0].to_string();
    let from = LinkElement::text(0, ID_FIELD, identity.clone());
    for set in &container.linksets {
        assert_eq!(
            set.links[0].from,
            std::slice::from_ref(&from),
            "{}",
            set.filename
        );
    }
    assert_eq!(targets(&container, SCOPE_LINKS), [[wall(A, 1)]]);
    let mut related = targets(&container, RELATED_LINKS).remove(0);
    related.sort();
    assert_eq!(related, [wall(A, 10), wall(B, 21)]);
    assert_eq!(targets(&container, EVIDENCE_LINKS), [[wall(A, 10)]]);
    assert_eq!(
        targets(&container, TOPIC_LINKS),
        [[LinkElement::text(3, TOPIC_FIELD, identity)]]
    );
    assert_eq!(
        targets(&container, RULE_LINKS),
        [[LinkElement::text(4, ID_FIELD, "rule-1")]]
    );
}

#[test]
fn a_finding_without_an_object_to_name_links_to_the_models() {
    let (_, export) = exported(vec![
        finding(id("a.ifc", "#3"), "no GlobalId"),
        finding(source("b.ifc"), "a whole model"),
        finding(Scope::Project, "the project"),
    ]);
    assert_eq!(
        targets(&export.container, SCOPE_LINKS),
        [
            vec![LinkElement::document(A)],
            vec![LinkElement::document(B)],
            vec![LinkElement::document(A), LinkElement::document(B)],
        ]
    );
    assert_eq!(export.unlinked, [id("a.ifc", "#3")]);
}

#[test]
fn a_locator_names_objects_only_in_the_ways_locators_do() {
    let evidence = |locator: &str| {
        let about = finding(id("a.ifc", "#1"), "one")
            .with_evidence([Evidence::exact(source("a.ifc"), locator)]);
        let (_, export) = exported(vec![about]);
        targets(&export.container, EVIDENCE_LINKS).remove(0)
    };
    let model = [LinkElement::document(A)];
    for (locator, expected) in [
        (
            "axiolid:distance:ifc-step:a.ifc/#1:ifc-step:b.ifc/#1",
            &[wall(A, 1), wall(B, 21)][..],
        ),
        // `#10` is not `#1`, and what follows an id is not part of it.
        ("footprint:ifc-step:a.ifc/#10", &[wall(A, 10)][..]),
        ("footprint:ifc-step:a.ifc/#100", &model[..]),
        (
            "ifc:sha256:ab:occurrence:#1/#10",
            &[wall(A, 1), wall(A, 10)][..],
        ),
        ("ifc:sha256:ab:attribute:#10:Tag #1", &[wall(A, 10)][..]),
        ("ifc:sha256:ab:attribute:#3:Name", &model[..]),
        // A number elsewhere names nothing.
        ("catalogue:#1", &model[..]),
        ("note about #1", &model[..]),
    ] {
        assert_eq!(evidence(locator), expected, "{locator}");
    }
}

#[test]
fn many_links_go_on_in_further_files() {
    let findings: Vec<Finding> = (0..10_050)
        .map(|n| finding(id("a.ifc", "#1"), &format!("finding {n}")))
        .collect();
    let (_, export) = exported(findings);
    let names: Vec<&str> = export
        .container
        .linksets
        .iter()
        .map(|set| set.filename.as_str())
        .filter(|name| name.starts_with(SCOPE_LINKS))
        .collect();
    assert_eq!(names, ["finding-scope.rdf", "finding-scope-2.rdf"]);
    let links: usize = export.container.linksets[..2]
        .iter()
        .map(|set| set.links.len())
        .sum();
    assert_eq!(links, 10_050);
}

#[test]
fn the_profile_writes_a_report_whole_and_says_what_it_cannot_link() {
    let profile = IcddProfile::new("someone");
    assert_eq!(profile.id(), "icdd");
    let report = Report {
        findings: vec![finding(id("a.ifc", "#1"), "one")],
        ..Report::default()
    };
    let outcome = profile.export_report(&report);
    assert_eq!(outcome.degraded().count(), 1);
    assert_eq!(outcome.refused().count(), 0);
    let container = Container::read(&outcome.artifact.unwrap()).unwrap();
    let result = container.document(RESULT_FILE).unwrap().bytes().unwrap();
    assert_eq!(serde_json::from_slice::<Report>(result).unwrap(), report);
}

#[test]
fn a_file_name_is_one_plain_segment() {
    for (text, name) in [
        ("a.ifc", "a.ifc"),
        ("m.ifczip/m.ifc", "m.ifczip_m.ifc"),
        ("axioval:example/x", "axioval_example_x"),
        ("..", "__"),
        ("", "_"),
        ("a\\b\n", "a_b_"),
    ] {
        assert_eq!(file_name(text), name, "{text:?}");
    }
}
