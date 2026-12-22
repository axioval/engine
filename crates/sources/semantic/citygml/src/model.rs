//! A `CityGML` document read and checked into a [`CityModel`].

use std::collections::HashMap;

use axioval_city::{CityModel, CityParts, Format, Note, Vertices};
use axioval_engine::ReferenceSystem;
use thiserror::Error;

use crate::geometry::Reader;
use crate::xml::{self, Key, Module, Node, Refusal, Space};
use crate::{CITYGML_SOURCE, objects};

/// The most bytes a file may hold: 256 MiB, as a `CityJSON` file.
pub const MAX_BYTES: usize = 256 << 20;

/// Why a `CityGML` file is refused.
#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum CityGmlError {
    /// The file is larger than [`MAX_BYTES`].
    #[error("the CityGML file holds {0} bytes, more than the {MAX_BYTES} read")]
    TooLarge(usize),
    /// The file is no well-formed XML, or states what cannot be.
    #[error("the CityGML file is malformed: {0}")]
    Malformed(String),
    /// The document is no `CityGML` city model of a version read.
    #[error("{0}")]
    Unsupported(String),
    /// The evidence session could not be constructed.
    #[error("failed to construct the evidence session: {0}")]
    Session(String),
}

impl From<Refusal> for CityGmlError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Unsupported(why) => Self::Unsupported(why),
            Refusal::Malformed(why) => Self::Malformed(why),
        }
    }
}

/// The versions read.
const VERSIONS: [&str; 1] = ["2.0"];

/// Whether `bytes` are XML whose root element is of a `CityGML` namespace, of
/// any version.
#[must_use]
pub fn is_city_gml(bytes: &[u8]) -> bool {
    xml::is_city(bytes)
}

/// Reads a `CityGML` 2.0 document.
///
/// # Errors
///
/// A file larger than [`MAX_BYTES`], not UTF-8 or not XML, of another version
/// or none; a document type; elements nested too deep; two elements with one
/// id; a reference to no element, out of the document, or leading back to
/// itself; geometries in different reference systems; a ring that is not
/// closed; what [`CityModel::new`] refuses.
pub fn read_city_gml(bytes: &[u8]) -> Result<CityModel, CityGmlError> {
    if bytes.len() > MAX_BYTES {
        return Err(CityGmlError::TooLarge(bytes.len()));
    }
    let document = xml::parse(bytes)?;
    let version = VERSIONS
        .into_iter()
        .find(|version| *version == document.version)
        .ok_or_else(|| {
            CityGmlError::Unsupported(format!(
                "CityGML version {} is not read; version {} is",
                document.version,
                VERSIONS.join(" and ")
            ))
        })?;
    let root = &document.root;
    if root.space != Space::City(Module::Core) || &*root.name != "CityModel" {
        return Err(CityGmlError::Unsupported(format!(
            "the document is a `{}`, no `CityModel`",
            root.name
        )));
    }
    let mut survey = Survey::default();
    survey.walk(root, false).map_err(CityGmlError::Malformed)?;
    let mut reader = Reader::new(&survey.by_id, survey.elements);
    let read = objects::read(root, &mut reader).map_err(CityGmlError::Malformed)?;
    let mut notes = read.notes;
    if survey.appearance {
        notes.push(Note {
            code: "appearance-not-read".into(),
            message: "the file's textures and materials are not read".into(),
            locator: "appearance".into(),
        });
    }
    CityModel::new(CityParts {
        format: Format {
            name: "CityGML",
            key: CITYGML_SOURCE,
            version,
        },
        reference_system: survey.system.map(|(_, name)| name.to_owned()),
        objects: read.objects,
        vertices: Vertices::Written(reader.city.vertices),
        templates: reader.templates,
        template_vertices: reader.library.vertices,
        notes,
    })
    .map_err(CityGmlError::Malformed)
}

/// What the whole document states: its elements by id, and its one
/// reference system.
#[derive(Default)]
struct Survey<'a> {
    by_id: HashMap<&'a str, &'a Node>,
    system: Option<(Option<ReferenceSystem>, &'a str)>,
    appearance: bool,
    elements: usize,
}

impl<'a> Survey<'a> {
    /// `local` within a template, whose coordinates are its own.
    fn walk(&mut self, node: &'a Node, local: bool) -> Result<(), String> {
        self.elements += 1;
        if let Some(id) = node.attribute(Key::Id)
            && self.by_id.insert(id, node).is_some()
        {
            return Err(format!("two elements have the id `{id}`"));
        }
        self.appearance |= node.space == Space::City(Module::Appearance);
        if let Some(name) = node.attribute(Key::Srs).filter(|_| !local) {
            let system = ReferenceSystem::parse(name);
            match &self.system {
                None => self.system = Some((system, name)),
                Some((known, first)) => {
                    let same = match (known, system) {
                        (Some(known), Some(system)) => *known == system,
                        _ => *first == name,
                    };
                    if !same {
                        return Err(format!(
                            "it mixes reference systems: {} is in `{name}`, others in `{first}`",
                            node.label()
                        ));
                    }
                }
            }
        }
        let local = local || matches!(&*node.name, "relativeGMLGeometry" | "relativeGeometry");
        node.children
            .iter()
            .try_for_each(|child| self.walk(child, local))
    }
}
