//! The member lists `documents` and `approvals` (#593): stated, never
//! estimated, a date read as a date and each member named by its citation.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    CapabilityRegistry, DocumentError, DocumentService, DocumentServiceHandle, Documents,
    MeasuredMember, Measurement, MemberValue, SourceSnapshot, StatedDocument, measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

fn certificate() -> StatedDocument {
    StatedDocument {
        locator: "#40".into(),
        identification: Some("Z-1".into()),
        name: None,
        description: Some("A certificate".into()),
        location: None,
        revision: None,
        purpose: None,
        format: None,
        status: None,
        valid_from: Ok(None),
        valid_until: Ok(Some("2030-06-30".parse().unwrap())),
        from_type: true,
    }
}

struct Stated(Vec<SourceSnapshot>);

impl DocumentService for Stated {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.0
    }

    fn documents(&self, object: &ObjectId) -> Result<Documents, DocumentError> {
        if object.local_id == "broken" {
            return Err(DocumentError::Unreadable("a loose end".into()));
        }
        let evidence = Evidence::exact(source(), format!("documents:{}", object.local_id));
        Documents::try_new(object.clone(), vec![certificate()], Vec::new(), evidence)
    }
}

fn members(object: &str, list: &str) -> Result<Vec<MeasuredMember>, String> {
    let (project, mut services) = Model::default()
        .object("door", "door")
        .object("broken", "door")
        .services();
    services
        .register(DocumentServiceHandle::new(Arc::new(Stated(vec![
            SourceSnapshot::try_new(source(), "r1", "sha256:1").unwrap(),
        ]))))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    measured_members(&services, &id(object), list).map_err(|error| error.to_string())
}

#[test]
fn a_document_is_listed_as_its_source_states_it() {
    let listed = members("door", "documents").unwrap();
    let [document] = &listed[..] else {
        panic!("{listed:?}");
    };
    assert!(document.certain && document.exact);
    // The first text by name is the one findings call it by.
    assert!(matches!(
        document.fields.values().find(|field| matches!(field, MemberValue::Text { .. })),
        Some(MemberValue::Text { text }) if text == "#40 (Z-1)"
    ));
    assert!(matches!(
        &document.fields["valid_until"],
        MemberValue::Date { value, .. } if value.to_string() == "2030-06-30"
    ));
    assert!(matches!(
        &document.fields["valid_from"],
        MemberValue::Measured(Measurement::Absent { .. })
    ));
    assert_eq!(members("door", "approvals"), Ok(Vec::new()));
    let why = members("broken", "documents").unwrap_err();
    assert!(why.contains("a loose end"), "{why}");
}

/// Documents are stated: evidence that is not exact is refused before they
/// reach a rule.
#[test]
fn documents_cited_approximate_are_refused() {
    let mut approximate = Evidence::exact(source(), "documents:door");
    approximate.exact = false;
    assert_eq!(
        Documents::try_new(id("door"), vec![certificate()], Vec::new(), approximate),
        Err(DocumentError::InexactEvidence)
    );
}
