//! ISO 21597-1 information containers (ICDD): a check's result, the models,
//! the rule packages and the issues in one self-describing archive, linked
//! to each other; and the project assembly read from one.
//!
//! - [`Container`] is a container's content, written by
//!   [`Container::to_bytes`] and read by [`Container::read`]. Reading what
//!   was written gives an equal container, and whatever a container of
//!   another origin holds beyond the type is listed in
//!   [`Container::foreign`], never dropped in silence.
//! - [`export()`] builds the container of a finished report, its findings
//!   linked to IFC objects by `GlobalId`.
//! - [`IcddProfile`] is the `icdd` export profile.
//! - [`ProjectAssembly`] records the documents of a project and the declared
//!   links between them, which [`ContainerReader`] reads from a container.
//!   It defines no federation, semantic identity or rule execution; those
//!   are the engine's.
//!
//! # The standard
//!
//! Index and linksets use the terms of the published Container and Linkset
//! ontologies (see [`vocab`]) and no term of our own. The ontology files
//! themselves are under ISO's customer licence, which does not permit
//! passing them on with this crate, so none is shipped: a container names
//! them by `owl:imports`, and [`Container::ontologies`] takes the copies a
//! host has obtained.
//!
//! # Containers of other origin
//!
//! An archive is read within [`Limits`]: every name is checked against
//! leaving its folder and held to its local header, two names alike but for
//! case are refused, and no entry unpacks to more than it declares.
//! Contradictions (a checksum that does not match, a link to a document the
//! index does not list) refuse the container. Queries and ontologies in one
//! are never run or loaded, and nothing is fetched from an address.
#![forbid(unsafe_code)]

mod container;
mod graph;
mod profile;
mod report;
pub mod vocab;

pub use container::{
    Container, ContainerDocument, Foreign, INDEX, Identifier, Limits, Link, LinkElement, Linkset,
    ONTOLOGY_RESOURCES, PAYLOAD_DOCUMENTS, PAYLOAD_TRIPLES, Place, ReadError, WriteError,
    declares_ontology,
};
pub use profile::{IcddProfile, file_name, package_document};
pub use report::{
    Contents, EVIDENCE_LINKS, Export, ExportError, GLOBAL_ID_FIELD, ID_FIELD, RELATED_LINKS,
    RESULT_FILE, RULE_LINKS, SCOPE_LINKS, TOPIC_FIELD, TOPIC_LINKS, export,
};

use std::collections::BTreeSet;

use thiserror::Error;

/// A project document with a stable assembly-local identifier.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Document {
    id: String,
    media_type: String,
    digest: String,
}

impl Document {
    /// Creates a document descriptor without reading its bytes.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        media_type: impl Into<String>,
        digest: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            media_type: media_type.into(),
            digest: digest.into(),
        }
    }
    /// Returns the assembly-local document identifier.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }
    /// Returns the declared media type.
    #[must_use]
    pub fn media_type(&self) -> &str {
        &self.media_type
    }
    /// Returns the producer-supplied content digest string.
    #[must_use]
    pub fn digest(&self) -> &str {
        &self.digest
    }
}

/// A declared directed relationship between two documents.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectLink {
    from: String,
    to: String,
    relation: String,
}

impl ProjectLink {
    /// Creates a link; endpoint existence is verified by assembly.
    #[must_use]
    pub fn new(
        from: impl Into<String>,
        to: impl Into<String>,
        relation: impl Into<String>,
    ) -> Self {
        Self {
            from: from.into(),
            to: to.into(),
            relation: relation.into(),
        }
    }
    /// Returns the origin document ID.
    #[must_use]
    pub fn from(&self) -> &str {
        &self.from
    }
    /// Returns the target document ID.
    #[must_use]
    pub fn to(&self) -> &str {
        &self.to
    }
    /// Returns the un-interpreted declared relationship.
    #[must_use]
    pub fn relation(&self) -> &str {
        &self.relation
    }
}

/// Validated project assembly with no federation behavior.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectAssembly {
    documents: Vec<Document>,
    links: Vec<ProjectLink>,
}

impl ProjectAssembly {
    /// Returns documents in the supplied manifest order.
    #[must_use]
    pub fn documents(&self) -> &[Document] {
        &self.documents
    }
    /// Returns links in the supplied manifest order.
    #[must_use]
    pub fn links(&self) -> &[ProjectLink] {
        &self.links
    }
}

/// Assembles an ICDD project manifest from external container data.
pub trait ProjectAssembler {
    /// Validates references without parsing or federating project contents.
    ///
    /// # Errors
    ///
    /// Returns [`ICDDAssemblyError::EmptyDocumentId`],
    /// [`ICDDAssemblyError::DuplicateDocument`], or
    /// [`ICDDAssemblyError::UnknownDocument`] for an invalid manifest.
    fn assemble(
        &self,
        documents: impl IntoIterator<Item = Document>,
        links: impl IntoIterator<Item = ProjectLink>,
    ) -> Result<ProjectAssembly, ICDDAssemblyError>;
}

/// In-memory conformance double for ICDD manifest assembly.
#[derive(Clone, Debug, Default)]
pub struct InMemoryProjectAssembler;

impl InMemoryProjectAssembler {
    /// Creates an in-memory manifest assembler.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl ProjectAssembler for InMemoryProjectAssembler {
    fn assemble(
        &self,
        documents: impl IntoIterator<Item = Document>,
        links: impl IntoIterator<Item = ProjectLink>,
    ) -> Result<ProjectAssembly, ICDDAssemblyError> {
        let documents: Vec<_> = documents.into_iter().collect();
        let mut ids = BTreeSet::new();
        for document in &documents {
            if document.id.is_empty() {
                return Err(ICDDAssemblyError::EmptyDocumentId);
            }
            if !ids.insert(document.id.clone()) {
                return Err(ICDDAssemblyError::DuplicateDocument {
                    id: document.id.clone(),
                });
            }
        }
        let links: Vec<_> = links.into_iter().collect();
        for link in &links {
            if !ids.contains(&link.from) {
                return Err(ICDDAssemblyError::UnknownDocument {
                    id: link.from.clone(),
                });
            }
            if !ids.contains(&link.to) {
                return Err(ICDDAssemblyError::UnknownDocument {
                    id: link.to.clone(),
                });
            }
        }
        Ok(ProjectAssembly { documents, links })
    }
}

/// The seam a project's container is read through.
pub trait IcddContainerReader {
    /// Reads external container data into an already-validated assembly.
    ///
    /// # Errors
    ///
    /// [`ICDDAssemblyError::Container`] when it cannot be read.
    fn read(&self, locator: &str) -> Result<ProjectAssembly, ICDDAssemblyError>;
}

/// Reads the container file at a path with the default [`Limits`].
///
/// Documents are identified by their place in the index (`document-1`), and
/// a link's relation is the file name of its linkset; see
/// [`Container::assembly`]. What the container holds beyond that is not in
/// an assembly: read it with [`Container::read`] to see
/// [`Container::foreign`].
#[derive(Clone, Copy, Debug, Default)]
pub struct ContainerReader;

impl IcddContainerReader for ContainerReader {
    fn read(&self, locator: &str) -> Result<ProjectAssembly, ICDDAssemblyError> {
        let refused = |detail: String| ICDDAssemblyError::Container {
            locator: locator.to_owned(),
            detail,
        };
        let bytes = std::fs::read(locator).map_err(|error| refused(error.to_string()))?;
        Container::read(&bytes)
            .map_err(|error| refused(error.to_string()))?
            .assembly()
    }
}

/// Errors produced by project assembly.
#[derive(Debug, Error, Eq, PartialEq)]
pub enum ICDDAssemblyError {
    /// Document IDs are required for deterministic link validation.
    #[error("project document ID must not be empty")]
    EmptyDocumentId,
    /// Multiple descriptors claimed an assembly-local ID.
    #[error("duplicate project document: {id}")]
    DuplicateDocument {
        /// Duplicate assembly-local document identifier.
        id: String,
    },
    /// A declared relationship points at no declared document.
    #[error("declared link references unknown project document: {id}")]
    UnknownDocument {
        /// Referenced but undeclared assembly-local document identifier.
        id: String,
    },
    /// A container could not be read.
    #[error("{locator}: {detail}")]
    Container {
        /// The container.
        locator: String,
        /// Why.
        detail: String,
    },
}
