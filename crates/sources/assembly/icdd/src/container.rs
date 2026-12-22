//! ISO 21597-1 containers: what one holds, written and read.
//!
//! One type, [`Container`], serves both ways: reading what
//! [`Container::to_bytes`] wrote gives an equal container.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{Cursor, Read as _, Write as _};

use sha2::{Digest as _, Sha256};
use thiserror::Error;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::graph::{Graph, Statements};
use crate::vocab::{
    CONFORMANCE_INDICATOR, CONTAINER_ONTOLOGY, LINKSET_ONTOLOGY, OWL_IMPORTS, OWL_ONTOLOGY, ct, ls,
};
use crate::{Document, ICDDAssemblyError, ProjectAssembly, ProjectLink};

/// The header file at the root, as the standard's own example containers
/// spell it. Read in any case.
pub const INDEX: &str = "index.rdf";
/// The folder of the ontologies.
pub const ONTOLOGY_RESOURCES: &str = "Ontology resources";
/// The folder of the documents.
pub const PAYLOAD_DOCUMENTS: &str = "Payload documents";
/// The folder of the linksets.
pub const PAYLOAD_TRIPLES: &str = "Payload triples";

/// The algorithm named beside each checksum written.
const CHECKSUM_ALGORITHM: &str = "SHA-256";

/// Namespace of the identities derived here.
const NAMESPACE: Uuid = Uuid::from_u128(0x2f0c_7a56_41de_4b0b_8d6e_93a1_5c7f_60e4);

/// How much a container may hold. The same bounds hold for writing, so
/// nothing is written that would not be read back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Entries of the archive.
    pub entries: usize,
    /// Bytes of one entry, unpacked.
    pub entry_bytes: u64,
    /// Bytes of every entry together, unpacked.
    pub total_bytes: u64,
    /// Bytes of one RDF file, unpacked.
    pub rdf_bytes: u64,
    /// RDF statements of the index and every linkset together.
    pub statements: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            entries: 10_000,
            entry_bytes: 2 << 30,
            total_bytes: 4 << 30,
            rdf_bytes: 64 << 20,
            statements: 4_000_000,
        }
    }
}

/// An information container.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Container {
    /// `ct:description` of the container.
    pub description: Option<String>,
    /// The name of the party that publishes it (`ct:publishedBy`), which
    /// the standard requires.
    pub publisher: Option<String>,
    /// `ct:creationDate`, an `xsd:dateTime`.
    pub created: Option<String>,
    /// The documents, in the order the index lists them.
    pub documents: Vec<ContainerDocument>,
    /// The linksets, in the order the index lists them.
    pub linksets: Vec<Linkset>,
    /// The files of the ontology folder, by name. Never interpreted.
    pub ontologies: BTreeMap<String, Vec<u8>>,
    /// What a container read holds beyond this type: statements, entries
    /// and checksums that were not understood. Always empty for a container
    /// written here, and never written.
    pub foreign: Vec<Foreign>,
}

/// One document of a container.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerDocument {
    /// `ct:name`.
    pub name: Option<String>,
    /// `ct:description`.
    pub description: Option<String>,
    /// `ct:filetype`, such as `ifc`.
    pub filetype: Option<String>,
    /// `ct:format`, a media type.
    pub format: Option<String>,
    /// Where it is.
    pub place: Place,
}

/// Where a document is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// In the container (`ct:InternalDocument`).
    Internal {
        /// `ct:filename`: its path below `Payload documents`.
        filename: String,
        /// Its bytes.
        bytes: Vec<u8>,
    },
    /// Elsewhere (`ct:ExternalDocument`).
    External {
        /// `ct:url`.
        url: String,
    },
    /// Every file of a folder of the container (`ct:FolderDocument`).
    Folder {
        /// `ct:foldername`: its path below `Payload documents`.
        foldername: String,
        /// Its files, by their path below the folder.
        files: BTreeMap<String, Vec<u8>>,
    },
    /// An internal document that is not in the container: asked for, or
    /// left out by whoever wrote it.
    Absent {
        /// `ct:filename`: the path it is listed under.
        filename: String,
        /// Whether it is asked for (`ct:requested`). One that is not is
        /// listed in [`Container::foreign`] and never written.
        requested: bool,
    },
    /// Of a kind an extension of the standard defines, so where it is was
    /// not read; [`Container::foreign`] lists what the index states of it.
    /// Never written.
    Unknown,
}

/// One file of links (`Payload triples`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linkset {
    /// `ct:filename`: its path below `Payload triples`.
    pub filename: String,
    /// Its links.
    pub links: Vec<Link>,
}

/// One link between documents, or elements in them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Link {
    /// The elements it starts from (`ls:hasFromLinkElement`).
    pub from: Vec<LinkElement>,
    /// The elements it leads to (`ls:hasToLinkElement`).
    pub to: Vec<LinkElement>,
    /// The elements it joins without a direction (`ls:hasLinkElement`).
    pub undirected: Vec<LinkElement>,
}

/// One end of a link.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LinkElement {
    /// The document, as its index in [`Container::documents`].
    pub document: usize,
    /// The element in the document; the whole document without one.
    pub identifier: Option<Identifier>,
}

impl LinkElement {
    /// The whole document at `document`.
    #[must_use]
    pub fn document(document: usize) -> Self {
        Self {
            document,
            identifier: None,
        }
    }
    /// The element whose `field` is `value` in the document at `document`.
    #[must_use]
    pub fn text(document: usize, field: &str, value: impl Into<String>) -> Self {
        Self {
            document,
            identifier: Some(Identifier::Text {
                value: value.into(),
                field: Some(field.to_owned()),
            }),
        }
    }
}

/// What names an element in a document.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Identifier {
    /// `ls:StringBasedIdentifier`, such as an IFC `GlobalId`.
    Text {
        /// `ls:identifier`.
        value: String,
        /// `ls:identifierField`: the field holding it.
        field: Option<String>,
    },
    /// `ls:URIBasedIdentifier`.
    Uri(String),
    /// `ls:QueryBasedIdentifier`. Never run.
    Query {
        /// `ls:queryLanguage`.
        language: String,
        /// `ls:queryExpression`.
        expression: String,
    },
}

/// Something a container holds that was not understood.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Foreign {
    /// The entry it is in.
    pub path: String,
    /// What it is.
    pub what: String,
}

impl Foreign {
    pub(crate) fn new(path: &str, what: impl Into<String>) -> Self {
        Self {
            path: path.to_owned(),
            what: what.into(),
        }
    }
}

impl fmt::Display for Foreign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.what)
    }
}

/// Why a container was not read. Nothing of it was taken then.
#[derive(Debug, Error)]
pub enum ReadError {
    /// It is no ZIP archive, or a damaged one.
    #[error("cannot read the archive: {0}")]
    Archive(String),
    /// It holds more than [`Limits`] allow.
    #[error("the container is refused as too large: {0}")]
    Limit(String),
    /// An entry or file name could lead outside its folder.
    #[error("unsafe name {0:?}")]
    UnsafeName(String),
    /// Two entries share a name but for its case, or one is a folder of
    /// another.
    #[error("two entries clash at {0:?}, ignoring case")]
    DuplicateName(String),
    /// An RDF file could not be parsed.
    #[error("{file}: {detail}")]
    Rdf {
        /// The entry.
        file: String,
        /// Why.
        detail: String,
    },
    /// It contradicts itself, or leaves out what the standard requires to
    /// make sense of it.
    #[error("invalid container: {0}")]
    Invalid(String),
}

/// Why a container was not written.
#[derive(Debug, Error)]
pub enum WriteError {
    /// The container cannot be stated in the standard's terms.
    #[error("cannot write the container: {0}")]
    Invalid(String),
    /// It would exceed the [`Limits`] it is read with.
    #[error("the container would be too large to read back: {0}")]
    Limit(String),
    /// The archive could not be written.
    #[error("cannot write the archive: {0}")]
    Archive(#[from] zip::result::ZipError),
    /// The RDF could not be written.
    #[error("cannot write the container's RDF: {0}")]
    Rdf(#[from] std::io::Error),
}

/// Refuses a path that is no plain relative one: empty, absolute, with a
/// backslash, a control character, or an empty, `.` or `..` segment.
fn is_safe(path: &str) -> bool {
    !path.contains(|c: char| c == '\\' || c.is_control())
        && path
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."))
}

fn folded(path: &str) -> String {
    path.to_lowercase()
}

fn hex(bytes: &[u8]) -> String {
    use fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

impl ContainerDocument {
    /// The document `bytes` stored as `filename` below `Payload documents`,
    /// named by its path, of the media type `format`.
    #[must_use]
    pub fn internal(
        filename: impl Into<String>,
        filetype: impl Into<String>,
        format: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Self {
        let filename = filename.into();
        Self {
            name: Some(filename.clone()),
            description: None,
            filetype: Some(filetype.into()),
            format: Some(format.into()),
            place: Place::Internal { filename, bytes },
        }
    }
    /// The document under another name.
    #[must_use]
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
    /// The document with a description.
    #[must_use]
    pub fn described(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
    /// Its bytes, when it is one file in the container.
    #[must_use]
    pub fn bytes(&self) -> Option<&[u8]> {
        match &self.place {
            Place::Internal { bytes, .. } => Some(bytes),
            _ => None,
        }
    }
    /// The path, folder or address the index states for it.
    #[must_use]
    pub fn location(&self) -> &str {
        match &self.place {
            Place::Internal { filename, .. } | Place::Absent { filename, .. } => filename,
            Place::External { url } => url,
            Place::Folder { foldername, .. } => foldername,
            Place::Unknown => "",
        }
    }
}

impl Link {
    /// A link from `from` to `to`.
    #[must_use]
    pub fn directed(from: LinkElement, to: Vec<LinkElement>) -> Self {
        Self {
            from: vec![from],
            to,
            undirected: Vec::new(),
        }
    }
    /// Every element, the ones it starts from first.
    pub fn elements(&self) -> impl Iterator<Item = &LinkElement> {
        self.from.iter().chain(&self.to).chain(&self.undirected)
    }
    /// The class of the standard that says most about it.
    fn class(&self) -> &'static str {
        match (self.from.len(), self.to.len(), self.undirected.len()) {
            (0, 0, 2) => "BinaryLink",
            (0, 0, _) => "Link",
            (1, 1, 0) => "DirectedBinaryLink",
            (1, _, _) => "Directed1toNLink",
            _ => "DirectedLink",
        }
    }
}

// Writing.

/// The entries of an archive to be, held to the limits.
struct Entries<'a> {
    limits: Limits,
    total: u64,
    names: BTreeSet<String>,
    files: Vec<(String, std::borrow::Cow<'a, [u8]>)>,
}

impl<'a> Entries<'a> {
    fn add(
        &mut self,
        folder: &str,
        path: &str,
        bytes: impl Into<std::borrow::Cow<'a, [u8]>>,
    ) -> Result<(), WriteError> {
        let bytes = bytes.into();
        if !is_safe(path) {
            return Err(WriteError::Invalid(format!("unsafe name {path:?}")));
        }
        let name = if folder.is_empty() {
            path.to_owned()
        } else {
            format!("{folder}/{path}")
        };
        if name.len() > usize::from(u16::MAX) {
            return Err(WriteError::Invalid("a name is too long".into()));
        }
        if !self.names.insert(folded(&name)) {
            return Err(WriteError::Invalid(format!(
                "two entries are named {name:?}, ignoring case"
            )));
        }
        let size = bytes.len() as u64;
        self.total += size;
        if size > self.limits.entry_bytes || self.total > self.limits.total_bytes {
            return Err(WriteError::Limit(format!(
                "{name:?} brings it to {} bytes",
                self.total
            )));
        }
        // The three folders are entries too.
        if self.files.len() + 3 >= self.limits.entries {
            return Err(WriteError::Limit(format!(
                "more than {} entries",
                self.limits.entries
            )));
        }
        self.files.push((name, bytes));
        Ok(())
    }

    fn rdf(
        &mut self,
        folder: &str,
        path: &str,
        statements: &Statements,
        prefix: (&str, &str),
    ) -> Result<(), WriteError> {
        let bytes = statements.to_rdf_xml(&[prefix, ("owl", "http://www.w3.org/2002/07/owl#")])?;
        if bytes.len() as u64 > self.limits.rdf_bytes {
            return Err(WriteError::Limit(format!(
                "{path:?} has {} bytes of RDF",
                bytes.len()
            )));
        }
        self.add(folder, path, bytes)
    }
}

/// Refuses a text XML cannot carry unchanged.
fn plain<'a>(text: &'a str, what: &str) -> Result<&'a str, WriteError> {
    if text
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
    {
        return Err(WriteError::Invalid(format!(
            "{what} {text:?} holds a control character"
        )));
    }
    Ok(text)
}

/// Whether `text` is an `xsd:dateTime` in the years 0001 to 9999 with a
/// time zone of whole hours and minutes or none.
fn is_date_time(text: &str) -> bool {
    let digits = |range: std::ops::Range<usize>| -> Option<u32> {
        let part = text.get(range)?;
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let fields = (|| {
        let bytes = text.as_bytes();
        let marks = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
        if marks.iter().any(|(at, mark)| bytes.get(*at) != Some(mark)) {
            return None;
        }
        Some([
            digits(0..4)?,
            digits(5..7)?,
            digits(8..10)?,
            digits(11..13)?,
            digits(14..16)?,
            digits(17..19)?,
        ])
    })();
    let Some([year, month, day, hour, minute, second]) = fields else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        4 | 6 | 9 | 11 => 30,
        2 => 28 + u32::from(leap),
        1..=12 => 31,
        _ => 0,
    };
    if year == 0 || !(1..=days).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return false;
    }
    let mut rest = &text[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let end = fraction
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(fraction.len());
        if end == 0 {
            return false;
        }
        rest = &fraction[end..];
    }
    match rest.as_bytes() {
        [] | [b'Z'] => true,
        [b'+' | b'-', h1, h2, b':', m1, m2] => {
            let two = |a: &u8, b: &u8| {
                (a.is_ascii_digit() && b.is_ascii_digit())
                    .then(|| u32::from(a - b'0') * 10 + u32::from(b - b'0'))
            };
            matches!((two(h1, h2), two(m1, m2)), (Some(h), Some(m)) if h * 60 + m <= 840 && m < 60)
        }
        _ => false,
    }
}

impl Container {
    /// The document stored as `filename` below `Payload documents`.
    #[must_use]
    pub fn document(&self, filename: &str) -> Option<&ContainerDocument> {
        self.documents
            .iter()
            .find(|document| document.location() == filename && document.bytes().is_some())
    }

    /// The container as a project assembly: every document with its media
    /// type and digest (empty for one that is no file in the container),
    /// identified by its place in the index, and every pair of documents a
    /// link joins, related by the linkset's file name.
    ///
    /// # Errors
    ///
    /// Never for a container that was read.
    pub fn assembly(&self) -> Result<ProjectAssembly, ICDDAssemblyError> {
        use crate::ProjectAssembler as _;
        let id = |index: usize| format!("document-{}", index + 1);
        let documents = self.documents.iter().enumerate().map(|(index, document)| {
            Document::new(
                id(index),
                document.format.clone().unwrap_or_default(),
                document
                    .bytes()
                    .map(|bytes| format!("sha256:{}", sha256(bytes)))
                    .unwrap_or_default(),
            )
        });
        let mut links = BTreeSet::new();
        for set in &self.linksets {
            for link in &set.links {
                let mut pair = |from: &LinkElement, to: &LinkElement| {
                    links.insert((id(from.document), id(to.document), set.filename.clone()));
                };
                for from in &link.from {
                    link.to.iter().for_each(|to| pair(from, to));
                }
                for (index, from) in link.undirected.iter().enumerate() {
                    link.undirected[index + 1..]
                        .iter()
                        .for_each(|to| pair(from, to));
                }
            }
        }
        crate::InMemoryProjectAssembler::new().assemble(
            documents,
            links
                .into_iter()
                .map(|(from, to, relation)| ProjectLink::new(from, to, relation)),
        )
    }

    /// The identity every node of the container is named under: derived
    /// from what it holds, so the same content gives the same bytes.
    fn identity(&self) -> Uuid {
        let mut digest = Sha256::new();
        let mut field = |bytes: &[u8]| {
            digest.update((bytes.len() as u64).to_le_bytes());
            digest.update(bytes);
        };
        for text in [&self.description, &self.publisher, &self.created] {
            field(format!("{text:?}").as_bytes());
        }
        for document in &self.documents {
            let about = (
                &document.name,
                &document.description,
                &document.filetype,
                &document.format,
                document.location(),
            );
            field(format!("{about:?}").as_bytes());
            match &document.place {
                Place::Internal { bytes, .. } => field(&Sha256::digest(bytes)),
                Place::External { .. } => field(b"external"),
                Place::Absent { .. } | Place::Unknown => field(b"requested"),
                Place::Folder { files, .. } => {
                    for (name, bytes) in files {
                        field(name.as_bytes());
                        field(&Sha256::digest(bytes));
                    }
                }
            }
        }
        for set in &self.linksets {
            field(set.filename.as_bytes());
            for link in &set.links {
                field(format!("{link:?}").as_bytes());
            }
        }
        Uuid::new_v5(&NAMESPACE, &digest.finalize())
    }

    /// Writes the container with the default [`Limits`]. The same container
    /// gives the same bytes.
    ///
    /// # Errors
    ///
    /// [`WriteError::Invalid`] without a publisher, for a document without a
    /// name or, in the container, a file type (all required by the
    /// standard), an unsafe or repeated file name, a text XML cannot carry,
    /// a link of fewer than two elements or to no document, or anything in
    /// [`Container::foreign`], which would be lost; [`WriteError::Limit`]
    /// when it would not be read back.
    pub fn to_bytes(&self) -> Result<Vec<u8>, WriteError> {
        self.to_bytes_within(&Limits::default())
    }

    /// [`to_bytes`](Self::to_bytes) held to `limits`.
    ///
    /// # Errors
    ///
    /// As [`to_bytes`](Self::to_bytes).
    pub fn to_bytes_within(&self, limits: &Limits) -> Result<Vec<u8>, WriteError> {
        if let Some(foreign) = self.foreign.first() {
            return Err(WriteError::Invalid(format!(
                "it holds content that was not understood and would be lost ({foreign})"
            )));
        }
        let base = format!("urn:uuid:{}", self.identity());
        let mut entries = Entries {
            limits: *limits,
            total: 0,
            names: BTreeSet::new(),
            files: Vec::new(),
        };
        let index = self.index(&base)?;
        let mut statements = index.len();
        entries.rdf("", INDEX, &index, ("ct", &ct("")))?;
        for (name, bytes) in &self.ontologies {
            entries.add(ONTOLOGY_RESOURCES, name, bytes.as_slice())?;
        }
        for document in &self.documents {
            match &document.place {
                Place::Internal { filename, bytes } => {
                    entries.add(PAYLOAD_DOCUMENTS, filename, bytes.as_slice())?;
                }
                Place::Folder { foldername, files } => {
                    for (name, bytes) in files {
                        let path = format!("{foldername}/{name}");
                        entries.add(PAYLOAD_DOCUMENTS, &path, bytes.as_slice())?;
                    }
                }
                Place::External { .. } | Place::Absent { .. } | Place::Unknown => {}
            }
        }
        for (number, set) in self.linksets.iter().enumerate() {
            let rdf = self.linkset(set, &base, number + 1)?;
            statements += rdf.len();
            entries.rdf(PAYLOAD_TRIPLES, &set.filename, &rdf, ("ls", &ls("")))?;
        }
        if statements > limits.statements {
            return Err(WriteError::Limit(format!("{statements} RDF statements")));
        }
        archive(&entries.files)
    }

    fn index(&self, base: &str) -> Result<Statements, WriteError> {
        let mut index = Statements::new();
        index.is(base, OWL_ONTOLOGY);
        index.node(base, OWL_IMPORTS, CONTAINER_ONTOLOGY);
        let root = format!("{base}#container");
        let publisher_node = format!("{base}#publisher");
        index.is(&root, &ct("ContainerDescription"));
        index.text(&root, &ct("conformanceIndicator"), CONFORMANCE_INDICATOR);
        let publisher = self
            .publisher
            .as_deref()
            .ok_or_else(|| WriteError::Invalid("it names no publisher".into()))?;
        index.node(&root, &ct("publishedBy"), &publisher_node);
        if let Some(text) = &self.description {
            index.text(&root, &ct("description"), plain(text, "the description")?);
        }
        if let Some(date) = &self.created {
            if !is_date_time(date) {
                return Err(WriteError::Invalid(format!(
                    "the creation date {date:?} is not an xsd:dateTime"
                )));
            }
            index.typed(&root, &ct("creationDate"), date, "dateTime");
        }
        let document_node = |number: usize| format!("{base}#document-{number}");
        let linkset_node = |number: usize| format!("{base}#linkset-{number}");
        for number in 1..=self.documents.len() {
            index.node(&root, &ct("containsDocument"), &document_node(number));
        }
        for number in 1..=self.linksets.len() {
            index.node(&root, &ct("containsLinkset"), &linkset_node(number));
        }
        index.is(&publisher_node, &ct("Organisation"));
        index.text(
            &publisher_node,
            &ct("name"),
            plain(publisher, "the publisher")?,
        );
        for (number, document) in self.documents.iter().enumerate() {
            state_document(&mut index, &document_node(number + 1), &root, document)?;
        }
        for (number, set) in self.linksets.iter().enumerate() {
            let node = linkset_node(number + 1);
            index.is(&node, &ct("Linkset"));
            let filename = plain(&set.filename, "the file name")?;
            index.text(&node, &ct("filename"), filename);
        }
        Ok(index)
    }

    fn linkset(&self, set: &Linkset, base: &str, number: usize) -> Result<Statements, WriteError> {
        let mut rdf = Statements::new();
        let header = format!("{base}#links-{number}");
        rdf.is(&header, OWL_ONTOLOGY);
        rdf.node(&header, OWL_IMPORTS, CONTAINER_ONTOLOGY);
        rdf.node(&header, OWL_IMPORTS, LINKSET_ONTOLOGY);
        for (at, link) in set.links.iter().enumerate() {
            let node = format!("{header}-{}", at + 1);
            if link.elements().count() < 2 || link.from.is_empty() != link.to.is_empty() {
                return Err(WriteError::Invalid(format!(
                    "link {} of {:?} joins fewer than two elements, or leads one way only by half",
                    at + 1,
                    set.filename
                )));
            }
            rdf.is(&node, &ls(link.class()));
            let element_node = |place: usize| format!("{node}-{}", place + 1);
            let (from, to) = (link.from.len(), link.from.len() + link.to.len());
            for place in 0..link.elements().count() {
                // Readers need not know the sub-properties, so both are
                // stated.
                rdf.node(&node, &ls("hasLinkElement"), &element_node(place));
                if place < from {
                    rdf.node(&node, &ls("hasFromLinkElement"), &element_node(place));
                } else if place < to {
                    rdf.node(&node, &ls("hasToLinkElement"), &element_node(place));
                }
            }
            for (place, element) in link.elements().enumerate() {
                if element.document >= self.documents.len() {
                    return Err(WriteError::Invalid(format!(
                        "link {} of {:?} names a document the container does not hold",
                        at + 1,
                        set.filename
                    )));
                }
                let node = element_node(place);
                rdf.is(&node, &ls("LinkElement"));
                let document = format!("{base}#document-{}", element.document + 1);
                rdf.node(&node, &ls("hasDocument"), &document);
                if let Some(identifier) = &element.identifier {
                    let named = format!("{node}-id");
                    rdf.node(&node, &ls("hasIdentifier"), &named);
                    state_identifier(&mut rdf, &named, identifier)?;
                }
            }
        }
        Ok(rdf)
    }

    /// Reads a container with the default [`Limits`].
    ///
    /// Everything it holds is either in the container returned or listed in
    /// its [`foreign`](Self::foreign).
    ///
    /// # Errors
    ///
    /// See [`ReadError`]; a checksum that does not match, a declared
    /// document or linkset that is missing and a link to a document the
    /// index does not list are [`ReadError::Invalid`].
    pub fn read(bytes: &[u8]) -> Result<Self, ReadError> {
        Self::read_within(bytes, &Limits::default())
    }

    /// [`read`](Self::read) held to `limits`.
    ///
    /// # Errors
    ///
    /// As [`read`](Self::read).
    pub fn read_within(bytes: &[u8], limits: &Limits) -> Result<Self, ReadError> {
        Reader::open(bytes, limits)?.container()
    }
}

fn state_document(
    index: &mut Statements,
    node: &str,
    root: &str,
    document: &ContainerDocument,
) -> Result<(), WriteError> {
    let location = plain(document.location(), "the file name")?;
    let missing = |what: &str| {
        WriteError::Invalid(format!(
            "the document {location:?} states no {what}, which the standard requires"
        ))
    };
    let internal = matches!(
        document.place,
        Place::Internal { .. } | Place::Absent { .. }
    );
    let class = match &document.place {
        Place::External { .. } => "ExternalDocument",
        Place::Folder { .. } => "FolderDocument",
        _ => "InternalDocument",
    };
    if matches!(
        document.place,
        Place::Unknown
            | Place::Absent {
                requested: false,
                ..
            }
    ) {
        return Err(WriteError::Invalid(format!(
            "the document {location:?} is neither in the container nor asked for"
        )));
    }
    index.is(node, &ct(class));
    if let Place::Internal { .. } = &document.place {
        index.is(node, &ct("SecuredDocument"));
    }
    index.node(node, &ct("belongsToContainer"), root);
    let name = document.name.as_deref().ok_or_else(|| missing("name"))?;
    index.text(node, &ct("name"), plain(name, "the name")?);
    match &document.place {
        Place::External { url } => index.typed(node, &ct("url"), url, "anyURI"),
        Place::Folder { files, .. } => {
            if !is_safe(location) || files.is_empty() {
                return Err(WriteError::Invalid(format!(
                    "the folder {location:?} is empty or has an unsafe name"
                )));
            }
            index.text(node, &ct("foldername"), location);
        }
        _ => {
            if !is_safe(location) {
                return Err(WriteError::Invalid(format!("unsafe name {location:?}")));
            }
            index.text(node, &ct("filename"), location);
        }
    }
    match &document.filetype {
        Some(filetype) => index.text(node, &ct("filetype"), plain(filetype, "the file type")?),
        None if internal => return Err(missing("file type")),
        None => {}
    }
    if let Some(format) = &document.format {
        index.text(node, &ct("format"), plain(format, "the format")?);
    }
    if let Some(text) = &document.description {
        index.text(node, &ct("description"), plain(text, "the description")?);
    }
    match &document.place {
        Place::Internal { bytes, .. } => {
            index.text(node, &ct("checksum"), &sha256(bytes));
            index.text(node, &ct("checksumAlgorithm"), CHECKSUM_ALGORITHM);
        }
        Place::Absent { .. } => index.typed(node, &ct("requested"), "true", "boolean"),
        _ => {}
    }
    Ok(())
}

fn state_identifier(
    rdf: &mut Statements,
    node: &str,
    identifier: &Identifier,
) -> Result<(), WriteError> {
    match identifier {
        Identifier::Text { value, field } => {
            rdf.is(node, &ls("StringBasedIdentifier"));
            rdf.text(node, &ls("identifier"), plain(value, "the identifier")?);
            if let Some(field) = field {
                let field = plain(field, "the identifier's field")?;
                rdf.text(node, &ls("identifierField"), field);
            }
        }
        Identifier::Uri(uri) => {
            rdf.is(node, &ls("URIBasedIdentifier"));
            rdf.typed(node, &ls("uri"), plain(uri, "the URI")?, "anyURI");
        }
        Identifier::Query {
            language,
            expression,
        } => {
            rdf.is(node, &ls("QueryBasedIdentifier"));
            let language = plain(language, "the query language")?;
            rdf.text(node, &ls("queryLanguage"), language);
            let expression = plain(expression, "the query")?;
            rdf.text(node, &ls("queryExpression"), expression);
        }
    }
    Ok(())
}

fn archive(entries: &[(String, std::borrow::Cow<'_, [u8]>)]) -> Result<Vec<u8>, WriteError> {
    // `DateTime::default` is 1980-01-01: nothing reads the clock.
    let options = SimpleFileOptions::default()
        .last_modified_time(zip::DateTime::default())
        .compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644);
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let mut write = |name: &str, bytes: &[u8]| -> Result<(), WriteError> {
        let large = bytes.len() as u64 >= u64::from(u32::MAX);
        writer.start_file(name, options.large_file(large))?;
        Ok(writer.write_all(bytes)?)
    };
    let (index, rest) = entries.split_at(1);
    for (name, bytes) in index {
        write(name, bytes)?;
    }
    // A reader looks for the three folders, which are empty at times.
    for folder in [ONTOLOGY_RESOURCES, PAYLOAD_DOCUMENTS, PAYLOAD_TRIPLES] {
        writer.add_directory(
            folder,
            options
                .compression_method(CompressionMethod::Stored)
                .unix_permissions(0o755),
        )?;
        for (name, bytes) in rest {
            if name.split_once('/').is_some_and(|(top, _)| top == folder) {
                let large = bytes.len() as u64 >= u64::from(u32::MAX);
                writer.start_file(name.as_str(), options.large_file(large))?;
                writer.write_all(bytes)?;
            }
        }
    }
    Ok(writer.finish()?.into_inner())
}

// Reading.

/// One file of an archive read, by its folded path.
struct Entry {
    name: String,
    bytes: Vec<u8>,
    taken: bool,
}

struct Reader {
    limits: Limits,
    statements: usize,
    entries: BTreeMap<String, Entry>,
    foreign: Vec<Foreign>,
}

impl Reader {
    /// Unpacks an archive within `limits`: every name checked and held
    /// against its local header, no two alike, and never more bytes than
    /// the entry declares.
    fn open(bytes: &[u8], limits: &Limits) -> Result<Self, ReadError> {
        let damaged = |error: zip::result::ZipError| ReadError::Archive(error.to_string());
        let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(damaged)?;
        if archive.len() > limits.entries {
            return Err(ReadError::Limit(format!(
                "it has {} entries, more than {}",
                archive.len(),
                limits.entries
            )));
        }
        // No duplicate, hidden or overlapping entry, and no name but the one
        // its local header states.
        archive.validate_header_consistency().map_err(damaged)?;
        let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
        let mut folders = BTreeSet::new();
        let mut total = 0_u64;
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).map_err(damaged)?;
            let name = std::str::from_utf8(file.name_raw())
                .map_err(|_| {
                    ReadError::UnsafeName(String::from_utf8_lossy(file.name_raw()).into_owned())
                })?
                .to_owned();
            let path = name.strip_suffix('/').unwrap_or(&name);
            if !is_safe(path) {
                return Err(ReadError::UnsafeName(name));
            }
            if path.len() < name.len() {
                if file.size() != 0 {
                    return Err(ReadError::Archive(format!(
                        "the folder {name:?} holds bytes"
                    )));
                }
                if !folders.insert(folded(path)) || entries.contains_key(&folded(path)) {
                    return Err(ReadError::DuplicateName(name));
                }
                continue;
            }
            let declared = file.size();
            total = total.saturating_add(declared);
            if declared > limits.entry_bytes || total > limits.total_bytes {
                return Err(ReadError::Limit(format!(
                    "{name:?} brings it to {total} bytes unpacked"
                )));
            }
            let mut unpacked = Vec::new();
            (&mut file)
                .take(declared.saturating_add(1))
                .read_to_end(&mut unpacked)
                .map_err(|error| ReadError::Archive(format!("{name:?}: {error}")))?;
            if unpacked.len() as u64 != declared {
                return Err(ReadError::Archive(format!(
                    "{name:?} does not unpack to the {declared} bytes it declares"
                )));
            }
            let entry = Entry {
                name: name.clone(),
                bytes: unpacked,
                taken: false,
            };
            if folders.contains(&folded(path)) || entries.insert(folded(path), entry).is_some() {
                return Err(ReadError::DuplicateName(name));
            }
        }
        // A file is no folder of another.
        for name in entries.keys() {
            for (at, _) in name.match_indices('/') {
                if entries.contains_key(&name[..at]) {
                    return Err(ReadError::DuplicateName(name[..at].to_owned()));
                }
            }
        }
        Ok(Self {
            limits: *limits,
            statements: 0,
            entries,
            foreign: Vec::new(),
        })
    }

    /// The entry `path` below `folder`, now taken; `None` when there is
    /// none.
    fn take(&mut self, folder: &str, path: &str) -> Result<Option<(String, Vec<u8>)>, ReadError> {
        if !is_safe(path) {
            return Err(ReadError::UnsafeName(path.to_owned()));
        }
        let key = if folder.is_empty() {
            folded(path)
        } else {
            folded(&format!("{folder}/{path}"))
        };
        let Some(entry) = self.entries.get_mut(&key) else {
            return Ok(None);
        };
        if entry.taken {
            return Err(ReadError::Invalid(format!(
                "the index lists {:?} twice",
                entry.name
            )));
        }
        entry.taken = true;
        Ok(Some((entry.name.clone(), std::mem::take(&mut entry.bytes))))
    }

    /// Every entry below `folder`, by its path there, now taken.
    fn take_below(&mut self, folder: &str) -> Result<BTreeMap<String, Vec<u8>>, ReadError> {
        let prefix = format!("{}/", folded(folder));
        let mut files = BTreeMap::new();
        let depth = folder.split('/').count();
        for (_, entry) in self
            .entries
            .range_mut(prefix.clone()..)
            .take_while(|(key, _)| key.starts_with(&prefix))
        {
            if entry.taken {
                return Err(ReadError::Invalid(format!(
                    "the index lists {:?} twice",
                    entry.name
                )));
            }
            entry.taken = true;
            // Folding can change a name's length, so the path is cut by
            // segments, not by the prefix.
            let path: Vec<&str> = entry.name.split('/').skip(depth).collect();
            files.insert(path.join("/"), std::mem::take(&mut entry.bytes));
        }
        Ok(files)
    }

    fn graph(&mut self, name: &str, bytes: &[u8]) -> Result<Graph, ReadError> {
        if bytes.len() as u64 > self.limits.rdf_bytes {
            return Err(ReadError::Limit(format!(
                "{name:?} has {} bytes of RDF",
                bytes.len()
            )));
        }
        let graph = Graph::parse(
            name,
            bytes,
            self.limits.statements - self.statements,
            usize::try_from(self.limits.rdf_bytes)
                .unwrap_or(usize::MAX)
                .saturating_mul(4),
        )?;
        self.statements += graph.len();
        Ok(graph)
    }

    fn container(mut self) -> Result<Container, ReadError> {
        let (name, bytes) = self
            .take("", INDEX)?
            .ok_or_else(|| ReadError::Invalid(format!("it has no {INDEX} at its root")))?;
        let index = self.graph(&name, &bytes)?;
        index.take_imports(&[CONTAINER_ONTOLOGY, LINKSET_ONTOLOGY]);
        let roots = index.of_class(&[ct("ContainerDescription")]);
        let [root] = roots[..] else {
            return Err(ReadError::Invalid(format!(
                "{name} describes {} containers, not one",
                roots.len()
            )));
        };
        index.is(root, &ct("ContainerDescription"));
        match index.text(root, &ct("conformanceIndicator"))? {
            Some(indicator) if indicator == CONFORMANCE_INDICATOR => {}
            Some(indicator) => self.foreign.push(Foreign::new(
                &name,
                format!(
                    "its conformance indicator is {indicator:?}, not {CONFORMANCE_INDICATOR:?}"
                ),
            )),
            None => self
                .foreign
                .push(Foreign::new(&name, "it states no conformance indicator")),
        }
        let mut container = Container {
            description: index.text(root, &ct("description"))?,
            created: index.text(root, &ct("creationDate"))?,
            publisher: publisher(&index, root)?,
            ..Container::default()
        };
        let mut places = BTreeMap::new();
        for node in index.nodes(root, &ct("containsDocument"))? {
            let document = self.document(&index, &node, root)?;
            places.insert(node, container.documents.len());
            container.documents.push(document);
        }
        for node in index.nodes(root, &ct("containsLinkset"))? {
            index.is(&node, &ct("Linkset"));
            let filename = index.text(&node, &ct("filename"))?.ok_or_else(|| {
                ReadError::Invalid(format!("the linkset <{node}> states no file name"))
            })?;
            let (path, bytes) = self.take(PAYLOAD_TRIPLES, &filename)?.ok_or_else(|| {
                ReadError::Invalid(format!("the linkset {filename:?} is not in it"))
            })?;
            let graph = self.graph(&path, &bytes)?;
            let links = links(&graph, &places)?;
            self.foreign.extend(graph.untaken());
            container.linksets.push(Linkset { filename, links });
        }
        self.foreign.extend(index.untaken());
        container.ontologies = self.take_below(ONTOLOGY_RESOURCES)?;
        for name in container.ontologies.keys() {
            if !["container.rdf", "linkset.rdf"].contains(&folded(name).as_str()) {
                self.foreign.push(Foreign::new(
                    &format!("{ONTOLOGY_RESOURCES}/{name}"),
                    "an ontology beyond the standard's own, not interpreted",
                ));
            }
        }
        for entry in self.entries.values().filter(|entry| !entry.taken) {
            self.foreign
                .push(Foreign::new(&entry.name, "the index does not list it"));
        }
        self.foreign.sort();
        container.foreign = self.foreign;
        Ok(container)
    }

    fn document(
        &mut self,
        index: &Graph,
        node: &str,
        root: &str,
    ) -> Result<ContainerDocument, ReadError> {
        let invalid = |detail: &str| ReadError::Invalid(format!("the document <{node}> {detail}"));
        for class in ["Document", "SecuredDocument"] {
            index.is(node, &ct(class));
        }
        let classes: Vec<&str> = ["InternalDocument", "ExternalDocument", "FolderDocument"]
            .into_iter()
            .filter(|class| index.is(node, &ct(class)))
            .collect();
        let class = match classes[..] {
            [] => "",
            [class] => class,
            _ => return Err(invalid("is of several kinds at once")),
        };
        if index
            .node(node, &ct("belongsToContainer"))?
            .is_some_and(|container| container != root)
        {
            return Err(invalid("belongs to another container"));
        }
        let requested = match index.text(node, &ct("requested"))?.as_deref() {
            None | Some("false" | "0") => false,
            Some("true" | "1") => true,
            Some(_) => return Err(invalid("has a ct:requested that is no boolean")),
        };
        let checksum = index.text(node, &ct("checksum"))?;
        let algorithm = index.text(node, &ct("checksumAlgorithm"))?;
        let place = match class {
            "ExternalDocument" => Place::External {
                url: index
                    .text(node, &ct("url"))?
                    .ok_or_else(|| invalid("states no address"))?,
            },
            "" => Place::Unknown,
            "FolderDocument" => {
                let foldername = index
                    .text(node, &ct("foldername"))?
                    .ok_or_else(|| invalid("states no folder"))?;
                if !is_safe(&foldername) {
                    return Err(ReadError::UnsafeName(foldername));
                }
                let files = self.take_below(&format!("{PAYLOAD_DOCUMENTS}/{foldername}"))?;
                if files.is_empty() {
                    return Err(invalid("is a folder that is not in the container"));
                }
                Place::Folder { foldername, files }
            }
            _ => {
                let filename = index
                    .text(node, &ct("filename"))?
                    .ok_or_else(|| invalid("states no file name"))?;
                if let Some((_, bytes)) = self.take(PAYLOAD_DOCUMENTS, &filename)? {
                    Place::Internal { filename, bytes }
                } else {
                    if !requested {
                        self.foreign.push(Foreign::new(
                            &format!("{PAYLOAD_DOCUMENTS}/{filename}"),
                            "the index lists it, and it is not in the container",
                        ));
                    }
                    Place::Absent {
                        filename,
                        requested,
                    }
                }
            }
        };
        if requested && !matches!(place, Place::Absent { .. }) {
            self.foreign.push(Foreign::new(
                INDEX,
                format!("the document <{node}> is marked as requested, though it is there"),
            ));
        }
        let document = ContainerDocument {
            name: index.text(node, &ct("name"))?,
            description: index.text(node, &ct("description"))?,
            filetype: index.text(node, &ct("filetype"))?,
            format: index.text(node, &ct("format"))?,
            place,
        };
        let known = algorithm
            .as_deref()
            .is_some_and(|name| name.replace('-', "").eq_ignore_ascii_case("sha256"));
        match (document.bytes(), &checksum) {
            (Some(bytes), Some(sum)) if known => {
                if !sum.eq_ignore_ascii_case(&sha256(bytes)) {
                    return Err(invalid("does not match its checksum"));
                }
            }
            (_, None) if algorithm.is_none() => {}
            _ => self.foreign.push(Foreign::new(
                INDEX,
                format!("the checksum of the document <{node}> is not verified"),
            )),
        }
        Ok(document)
    }
}

/// Whether `bytes` are an RDF/XML file declaring the ontology `iri`, such as
/// [`vocab::CONTAINER_ONTOLOGY`](crate::vocab::CONTAINER_ONTOLOGY).
#[must_use]
pub fn declares_ontology(bytes: &[u8], iri: &str) -> bool {
    Graph::parse("ontology", bytes, 100_000, 1 << 26).is_ok_and(|graph| graph.is(iri, OWL_ONTOLOGY))
}

/// The name of the party that publishes `root`.
fn publisher(index: &Graph, root: &str) -> Result<Option<String>, ReadError> {
    let Some(party) = index.node(root, &ct("publishedBy"))? else {
        return Ok(None);
    };
    for class in ["Party", "Organisation", "Person"] {
        index.is(&party, &ct(class));
    }
    index.text(&party, &ct("name"))
}

fn links(graph: &Graph, documents: &BTreeMap<String, usize>) -> Result<Vec<Link>, ReadError> {
    const CLASSES: [&str; 5] = [
        "Link",
        "BinaryLink",
        "DirectedLink",
        "DirectedBinaryLink",
        "Directed1toNLink",
    ];
    graph.take_imports(&[CONTAINER_ONTOLOGY, LINKSET_ONTOLOGY]);
    let classes = CLASSES.map(ls);
    let mut found = Vec::new();
    for node in graph.of_class(&classes) {
        for class in &classes {
            graph.is(node, class);
        }
        let from = graph.nodes(node, &ls("hasFromLinkElement"))?;
        let to = graph.nodes(node, &ls("hasToLinkElement"))?;
        let all = graph.nodes(node, &ls("hasLinkElement"))?;
        let directed: BTreeSet<&String> = from.iter().chain(&to).collect();
        let undirected: Vec<&String> = all
            .iter()
            .filter(|element| !directed.contains(element))
            .collect();
        let read = |element: &String| link_element(graph, element, documents);
        found.push(Link {
            from: from.iter().map(read).collect::<Result<_, _>>()?,
            to: to.iter().map(read).collect::<Result<_, _>>()?,
            undirected: undirected.into_iter().map(read).collect::<Result<_, _>>()?,
        });
    }
    Ok(found)
}

fn link_element(
    graph: &Graph,
    node: &str,
    documents: &BTreeMap<String, usize>,
) -> Result<LinkElement, ReadError> {
    graph.is(node, &ls("LinkElement"));
    let target = graph.node(node, &ls("hasDocument"))?.ok_or_else(|| {
        ReadError::Invalid(format!("the link element <{node}> names no document"))
    })?;
    let document = *documents.get(&target).ok_or_else(|| {
        ReadError::Invalid(format!(
            "the link element <{node}> names <{target}>, which the index does not list"
        ))
    })?;
    let identifier = graph
        .node(node, &ls("hasIdentifier"))?
        .map(|named| identifier(graph, &named))
        .transpose()?;
    Ok(LinkElement {
        document,
        identifier,
    })
}

fn identifier(graph: &Graph, node: &str) -> Result<Identifier, ReadError> {
    graph.is(node, &ls("Identifier"));
    let required = |term: &str| {
        graph.text(node, &ls(term))?.ok_or_else(|| {
            ReadError::Invalid(format!("the identifier <{node}> states no ls:{term}"))
        })
    };
    let kinds: Vec<&str> = [
        "StringBasedIdentifier",
        "URIBasedIdentifier",
        "QueryBasedIdentifier",
    ]
    .into_iter()
    .filter(|class| graph.is(node, &ls(class)))
    .collect();
    match kinds[..] {
        ["StringBasedIdentifier"] => Ok(Identifier::Text {
            value: required("identifier")?,
            field: graph.text(node, &ls("identifierField"))?,
        }),
        ["URIBasedIdentifier"] => Ok(Identifier::Uri(required("uri")?)),
        ["QueryBasedIdentifier"] => Ok(Identifier::Query {
            language: required("queryLanguage")?,
            expression: required("queryExpression")?,
        }),
        _ => Err(ReadError::Invalid(format!(
            "the identifier <{node}> is not of exactly one kind"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::{is_date_time, is_safe};

    #[test]
    fn unsafe_paths_are_told_from_plain_ones() {
        for path in ["a", "a/b.ifc", "Prüfung 1.ifc", "a..b", "x@base.ifc"] {
            assert!(is_safe(path), "{path}");
        }
        for path in [
            "", "/a", "a/", "a//b", "..", "a/../b", "./a", "a\\b", "a\nb",
        ] {
            assert!(!is_safe(path), "{path:?}");
        }
    }

    #[test]
    fn a_date_is_an_xsd_date_time() {
        for date in [
            "2026-09-26T10:00:00Z",
            "2024-02-29T23:59:59",
            "2018-05-28T14:13:28.167",
            "2026-09-26T10:00:00.5+14:00",
        ] {
            assert!(is_date_time(date), "{date}");
        }
        for date in [
            "",
            "2026-09-26",
            "2025-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-09-26T24:00:01Z",
            "2026-09-26T10:00:00.Z",
            "2026-09-26T10:00:00+14:01",
            "2026-09-26 10:00:00Z",
            "2026-09-2éT10:00:00Z",
        ] {
            assert!(!is_date_time(date), "{date}");
        }
    }
}
