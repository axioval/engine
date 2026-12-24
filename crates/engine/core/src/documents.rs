//! Documents and approvals: what a source states an object refers to, such
//! as a manual, a certificate, a test report or an approval by an authority.
//!
//! A source states them of an object or of its type, whose occurrences share
//! them ([`StatedDocument::from_type`]). Every fact is the source's own words;
//! one it does not state is `None`, never one guessed from another. A date that
//! is stated and cannot be read refuses that date alone. Nothing here opens a
//! document or tells whether its location can be reached.

use std::sync::Arc;

use axioval_ir::{Date, Evidence, ObjectId, SourceId};
use thiserror::Error;

use crate::services::reviewable_exact_evidence;
use crate::{SnapshotBoundService, SourceSnapshot};

/// Why an object's documents cannot be read.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum DocumentError {
    /// The service does not cover the object's source.
    #[error("{}", message!("document service does not cover source `{value}`", value = _0))]
    UncoveredSource(SourceId),
    /// The object is not part of the source.
    #[error("{}", message!("object `{value}` is not in the source", value = _0))]
    UnknownObject(ObjectId),
    /// Statements the source cannot tell apart.
    #[error("{}", message!("documents conflict: {value}", value = _0))]
    Conflicting(String),
    /// A document or its association is malformed.
    #[error("{}", message!("documents cannot be read: {value}", value = _0))]
    Unreadable(String),
    /// A document states no identity.
    #[error("{}", message!("a document or approval of {value} states no identity", value = _0))]
    Invalid(ObjectId),
    /// The evidence is not exact, not reviewable, or from another source.
    #[error("document evidence is not exact and reviewable")]
    InexactEvidence,
    /// The answer is about another object.
    #[error("document answer is about another object")]
    ResponseRequestMismatch,
}

/// A date a source may state, or why the one it states cannot be read.
pub type StatedDate = Result<Option<Date>, String>;

/// A document an object refers to, as its source states it.
#[derive(Clone, Debug, PartialEq)]
pub struct StatedDocument {
    /// The document's identity in its source (`#32`).
    pub locator: String,
    /// The number or code identifying it.
    pub identification: Option<String>,
    /// Its name.
    pub name: Option<String>,
    /// What it holds, in words.
    pub description: Option<String>,
    /// Where it lies, such as a URI or a path.
    pub location: Option<String>,
    /// Its revision.
    pub revision: Option<String>,
    /// What it is for.
    pub purpose: Option<String>,
    /// Its format, such as `application/pdf`.
    pub format: Option<String>,
    /// Its status, in the source's own term (`FINAL`).
    pub status: Option<String>,
    /// The first day it is valid.
    pub valid_from: StatedDate,
    /// The last day it is valid.
    pub valid_until: StatedDate,
    /// Whether the object's type states it, not the object itself.
    pub from_type: bool,
}

/// An approval an object refers to, as its source states it.
#[derive(Clone, Debug, PartialEq)]
pub struct StatedApproval {
    /// The approval's identity in its source.
    pub locator: String,
    /// The number or code identifying it.
    pub identification: Option<String>,
    /// Its name.
    pub name: Option<String>,
    /// What is approved, in words.
    pub description: Option<String>,
    /// Its status, in the source's own term (`approved`).
    pub status: Option<String>,
    /// The level it was given at.
    pub level: Option<String>,
    /// What qualifies it, such as a condition.
    pub qualifier: Option<String>,
    /// The day it was given.
    pub approved_on: StatedDate,
    /// Whether the object's type states it, not the object itself.
    pub from_type: bool,
}

/// The documents and approvals of one object.
#[derive(Clone, Debug, PartialEq)]
pub struct Documents {
    object: ObjectId,
    stated: Vec<StatedDocument>,
    approvals: Vec<StatedApproval>,
    evidence: Evidence,
}

impl Documents {
    /// What `object` refers to in the source's order, and the exact,
    /// reviewable evidence of the object's source the statement comes from.
    ///
    /// # Errors
    ///
    /// [`DocumentError::InexactEvidence`] for evidence that is not exact,
    /// reviewable or of the object's source, [`DocumentError::Invalid`] for
    /// a document or approval without an identity.
    pub fn try_new(
        object: ObjectId,
        documents: Vec<StatedDocument>,
        approvals: Vec<StatedApproval>,
        evidence: Evidence,
    ) -> Result<Self, DocumentError> {
        if !reviewable_exact_evidence(&evidence) || evidence.source != object.source {
            return Err(DocumentError::InexactEvidence);
        }
        if documents
            .iter()
            .map(|document| &document.locator)
            .chain(approvals.iter().map(|approval| &approval.locator))
            .any(|locator| locator.trim().is_empty())
        {
            return Err(DocumentError::Invalid(object));
        }
        Ok(Self {
            object,
            stated: documents,
            approvals,
            evidence,
        })
    }

    /// The object.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// The documents it refers to; none where the source states none.
    #[must_use]
    pub fn documents(&self) -> &[StatedDocument] {
        &self.stated
    }

    /// The approvals it refers to; none where the source states none.
    #[must_use]
    pub fn approvals(&self) -> &[StatedApproval] {
        &self.approvals
    }

    /// Where the statement comes from.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

/// Reads the documents and approvals objects refer to.
pub trait DocumentService: Send + Sync + 'static {
    /// Exact source snapshots this service answers for.
    // gate: reads
    fn source_snapshots(&self) -> &[SourceSnapshot];
    /// The documents and approvals of `object` as its source states them.
    // gate: reads
    fn documents(&self, object: &ObjectId) -> Result<Documents, DocumentError>;
}

/// Cloneable, type-erased document service.
#[derive(Clone)]
pub struct DocumentServiceHandle(Arc<dyn DocumentService>);

impl DocumentServiceHandle {
    /// Wraps a trusted document service.
    #[must_use]
    pub fn new(service: Arc<dyn DocumentService>) -> Self {
        Self(service)
    }

    /// The documents and approvals of `object`. Objects of an uncovered
    /// source are refused, and so is an answer about another object.
    pub fn documents(&self, object: &ObjectId) -> Result<Documents, DocumentError> {
        if !self
            .0
            .source_snapshots()
            .iter()
            .any(|snapshot| *snapshot.source() == object.source)
        {
            return Err(DocumentError::UncoveredSource(object.source.clone()));
        }
        let documents = crate::timing::host("documents", || self.0.documents(object))?;
        if documents.object() != object {
            return Err(DocumentError::ResponseRequestMismatch);
        }
        Ok(documents)
    }
}

impl SnapshotBoundService for DocumentServiceHandle {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        self.0.source_snapshots()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }

    fn approval(locator: &str) -> StatedApproval {
        StatedApproval {
            locator: locator.into(),
            identification: Some("Z-1".into()),
            name: None,
            description: None,
            status: None,
            level: None,
            qualifier: None,
            approved_on: Ok(None),
            from_type: false,
        }
    }

    struct Fixed(Vec<SourceSnapshot>);

    impl DocumentService for Fixed {
        fn source_snapshots(&self) -> &[SourceSnapshot] {
            &self.0
        }
        fn documents(&self, _: &ObjectId) -> Result<Documents, DocumentError> {
            let object = id("#1");
            let evidence = Evidence::exact(object.source.clone(), "documents:#1");
            Documents::try_new(object, Vec::new(), vec![approval("#2")], evidence)
        }
    }

    #[test]
    fn an_answer_is_exact_identified_and_of_the_object_asked() {
        let object = id("#1");
        let evidence = Evidence::exact(object.source.clone(), "documents:#1");
        let mut approximate = evidence.clone();
        approximate.exact = false;
        assert_eq!(
            Documents::try_new(object.clone(), Vec::new(), Vec::new(), approximate),
            Err(DocumentError::InexactEvidence)
        );
        assert_eq!(
            Documents::try_new(object.clone(), Vec::new(), vec![approval(" ")], evidence),
            Err(DocumentError::Invalid(object.clone()))
        );
        let snapshot = SourceSnapshot::try_new(object.source.clone(), "r1", "sha256:x").unwrap();
        let handle = DocumentServiceHandle::new(Arc::new(Fixed(vec![snapshot])));
        assert_eq!(handle.documents(&object).unwrap().approvals().len(), 1);
        assert_eq!(
            handle.documents(&id("#9")),
            Err(DocumentError::ResponseRequestMismatch)
        );
        let other = ObjectId::new(SourceId::new("cad", "n").unwrap(), "#1").unwrap();
        assert!(matches!(
            handle.documents(&other),
            Err(DocumentError::UncoveredSource(_))
        ));
    }
}
