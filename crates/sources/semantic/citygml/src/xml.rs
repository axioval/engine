//! The document as a tree of elements, read defensively.
//!
//! Elements are told by namespace, never by prefix: one document's `bldg:`
//! is another's `b:`. A document type is refused, so no entity can be
//! declared and none is ever fetched or expanded; of the references only the
//! five XML predefines and characters are read. The tree's depth, an
//! element's attributes and the document's size are bounded.

use std::collections::HashSet;
use std::sync::Arc;

use quick_xml::NsReader;
use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;

/// The deepest an element may lie. A city model nests a few dozen deep.
const MAX_DEPTH: usize = 256;

/// The most attributes an element may have.
const MAX_ATTRIBUTES: usize = 64;

/// What an element's namespace is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Space {
    /// `CityGML`'s core or one of its modules.
    City(Module),
    /// GML.
    Gml,
    /// Any other: an application domain extension's, an address's.
    Other,
}

/// The `CityGML` modules, in both versions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Module {
    Core,
    Appearance,
    Bridge,
    Building,
    CityFurniture,
    CityObjectGroup,
    Construction,
    Generics,
    LandUse,
    Relief,
    Transportation,
    Tunnel,
    Vegetation,
    WaterBody,
    /// A module nothing is read from (dynamizers, versions, point clouds).
    Unread,
}

impl Module {
    fn named(name: &str) -> Self {
        match name {
            "" => Self::Core,
            "appearance" => Self::Appearance,
            "bridge" => Self::Bridge,
            "building" => Self::Building,
            "cityfurniture" => Self::CityFurniture,
            "cityobjectgroup" => Self::CityObjectGroup,
            "construction" => Self::Construction,
            "generics" => Self::Generics,
            "landuse" => Self::LandUse,
            "relief" => Self::Relief,
            "transportation" => Self::Transportation,
            "tunnel" => Self::Tunnel,
            "vegetation" => Self::Vegetation,
            "waterbody" => Self::WaterBody,
            _ => Self::Unread,
        }
    }
}

const CITY: &str = "http://www.opengis.net/citygml/";
const GML: [&str; 2] = [
    "http://www.opengis.net/gml",
    "http://www.opengis.net/gml/3.2",
];
const XLINK: &str = "http://www.w3.org/1999/xlink";

/// The module and version of a `CityGML` namespace:
/// `http://www.opengis.net/citygml/<version>` is the core's,
/// `http://www.opengis.net/citygml/<module>/<version>` a module's.
fn city_namespace(uri: &str) -> Option<(&str, &str)> {
    let rest = uri.strip_prefix(CITY)?;
    Some(rest.split_once('/').unwrap_or(("", rest)))
}

/// One element: its attributes as far as they are read, its element children
/// in order and its own text.
#[derive(Debug)]
pub(crate) struct Node {
    pub(crate) space: Space,
    pub(crate) name: Arc<str>,
    attributes: Vec<(Key, String)>,
    pub(crate) children: Vec<Node>,
    text: String,
}

/// The attributes read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Key {
    /// `gml:id`.
    Id,
    /// `xlink:href`.
    Href,
    /// `srsName`.
    Srs,
    /// `srsDimension`.
    Dimension,
    /// `uom`.
    Unit,
    /// `name`, of a generic attribute.
    Name,
    /// `orientation`, of an orientable surface.
    Orientation,
}

impl Key {
    fn of(namespace: Option<&str>, name: &str) -> Option<Self> {
        match (namespace, name) {
            (Some(uri), "id") if GML.contains(&uri) => Some(Self::Id),
            (Some(XLINK), "href") => Some(Self::Href),
            (None, "srsName") => Some(Self::Srs),
            (None, "srsDimension") => Some(Self::Dimension),
            (None, "uom") => Some(Self::Unit),
            (None, "name") => Some(Self::Name),
            (None, "orientation") => Some(Self::Orientation),
            _ => None,
        }
    }
}

impl Node {
    /// The attribute `key`, without the spaces around it.
    pub(crate) fn attribute(&self, key: Key) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(known, _)| *known == key)
            .map(|(_, value)| value.trim())
    }

    /// Its own text, without the spaces around it.
    pub(crate) fn text(&self) -> &str {
        self.text.trim()
    }

    /// Whether it is the GML element `name`.
    pub(crate) fn is_gml(&self, name: &str) -> bool {
        self.space == Space::Gml && *self.name == *name
    }

    /// The first child of that local name.
    pub(crate) fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| *child.name == *name)
    }

    /// How a message names it: by its id, else by its element.
    pub(crate) fn label(&self) -> String {
        match self.attribute(Key::Id) {
            Some(id) => format!("`{id}`"),
            None => message!("a `{name}` without an id", name = self.name),
        }
    }
}

/// A document: its root, and the version its namespaces state.
pub(crate) struct Document {
    pub(crate) root: Node,
    pub(crate) version: String,
}

/// Why a document is not read.
pub(crate) enum Refusal {
    /// It is no such document at all.
    Unsupported(String),
    /// It is one, and wrong.
    Malformed(String),
}

impl From<String> for Refusal {
    fn from(why: String) -> Self {
        Self::Malformed(why)
    }
}

/// Whether the root element of `bytes` is of a `CityGML` namespace, of any
/// version. Nothing is refused here: a document that is, and is not read,
/// is refused by name when it is read.
pub(crate) fn is_city(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let text = text.trim_start_matches('\u{feff}');
    if !text.trim_ascii_start().starts_with('<') {
        return false;
    }
    let mut reader = NsReader::from_str(text);
    loop {
        match reader.read_resolved_event() {
            Ok((ResolveResult::Bound(namespace), Event::Start(_) | Event::Empty(_))) => {
                return city_namespace(namespace.0).is_some();
            }
            Ok((_, Event::Start(_) | Event::Empty(_) | Event::Eof)) | Err(_) => return false,
            Ok(_) => {}
        }
    }
}

/// Reads the whole document.
pub(crate) fn parse(bytes: &[u8]) -> Result<Document, Refusal> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Refusal::Unsupported("the CityGML document is not UTF-8".into()))?;
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = NsReader::from_str(text);
    let mut names: HashSet<Arc<str>> = HashSet::new();
    let mut version: Option<String> = None;
    let mut stack: Vec<Node> = Vec::new();
    let mut root: Option<Node> = None;
    loop {
        let event = reader
            .read_event()
            .map_err(|error| axioval_ir::wording::quoted(&error))?;
        let (start, empty) = match event {
            Event::Start(start) => (start, false),
            Event::Empty(start) => (start, true),
            Event::End(_) => {
                close(&mut stack, &mut root)?;
                continue;
            }
            Event::Eof => break,
            Event::DocType(_) => {
                return Err(Refusal::Malformed(
                    "it declares a document type, which could declare entities; none is read"
                        .into(),
                ));
            }
            other => {
                if let Some(text) = characters(&other)?
                    && let Some(node) = stack.last_mut()
                {
                    node.text.push_str(&text);
                }
                continue;
            }
        };
        if root.is_some() {
            return Err(Refusal::Malformed("it has a second root element".into()));
        }
        if stack.len() >= MAX_DEPTH {
            return Err(Refusal::Malformed(message!(
                "its elements lie more than {MAX_DEPTH} deep",
                MAX_DEPTH
            )));
        }
        let node = open(&reader, &start, &mut names, &mut version)?;
        stack.push(node);
        if empty {
            close(&mut stack, &mut root)?;
        }
    }
    match (root, version) {
        (Some(root), Some(version)) if stack.is_empty() => Ok(Document { root, version }),
        (Some(_), None) => Err(Refusal::Unsupported(
            "no element of the document is CityGML's".into(),
        )),
        _ => Err(Refusal::Malformed("an element is not closed".into())),
    }
}

fn close(stack: &mut Vec<Node>, root: &mut Option<Node>) -> Result<(), String> {
    let mut node = stack.pop().ok_or("an element closes twice")?;
    node.children.shrink_to_fit();
    match stack.last_mut() {
        Some(parent) => parent.children.push(node),
        None => *root = Some(node),
    }
    Ok(())
}

/// The characters an event stands for, `None` for one that is no text.
fn characters(event: &Event<'_>) -> Result<Option<String>, String> {
    Ok(match event {
        Event::Text(text) => Some(text.xml_content(XmlVersion::Implicit1_0).into_owned()),
        Event::CData(data) => Some(data.xml_content(XmlVersion::Implicit1_0).into_owned()),
        Event::GeneralRef(reference) => {
            if let Some(character) = reference
                .resolve_char_ref()
                .map_err(|e| axioval_ir::wording::quoted(&e))?
            {
                Some(character.to_string())
            } else {
                let name = reference.xml_content(XmlVersion::Implicit1_0);
                let known =
                    quick_xml::escape::resolve_predefined_entity(&name).ok_or_else(|| {
                        message!("it refers to the entity `{name}`, which is not read", name)
                    })?;
                Some(known.to_owned())
            }
        }
        _ => None,
    })
}

/// An element as it opens.
fn open(
    reader: &NsReader<&[u8]>,
    start: &BytesStart<'_>,
    names: &mut HashSet<Arc<str>>,
    version: &mut Option<String>,
) -> Result<Node, Refusal> {
    let malformed =
        |error: &dyn std::fmt::Display| Refusal::Malformed(axioval_ir::wording::quoted(error));
    let (namespace, local) = reader.resolver().resolve_element(start.name());
    let space = match namespace {
        ResolveResult::Bound(uri) => match city_namespace(uri.0) {
            Some((module, stated)) => {
                match version {
                    None => *version = Some(stated.to_owned()),
                    Some(known) if known == stated => {}
                    Some(known) => {
                        return Err(Refusal::Malformed(message!(
                            "it mixes elements of CityGML {known} and {stated}",
                            known,
                            stated
                        )));
                    }
                }
                Space::City(Module::named(module))
            }
            None if GML.contains(&uri.0) => Space::Gml,
            None => Space::Other,
        },
        ResolveResult::Unbound => Space::Other,
        ResolveResult::Unknown(prefix) => {
            return Err(Refusal::Malformed(message!(
                "the prefix `{prefix}` is bound to no namespace",
                prefix
            )));
        }
    };
    let local = local.as_ref();
    let name = names.get(local).cloned().unwrap_or_else(|| {
        let name: Arc<str> = Arc::from(local);
        names.insert(name.clone());
        name
    });
    let mut attributes = Vec::new();
    for (count, attribute) in start.attributes().enumerate() {
        if count >= MAX_ATTRIBUTES {
            return Err(Refusal::Malformed(message!(
                "a `{name}` has more than {MAX_ATTRIBUTES} attributes",
                name,
                MAX_ATTRIBUTES
            )));
        }
        let attribute = attribute.map_err(|error| malformed(&error))?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let namespace = match namespace {
            ResolveResult::Bound(uri) => Some(uri.0),
            ResolveResult::Unbound => None,
            ResolveResult::Unknown(_) => continue,
        };
        if let Some(key) = Key::of(namespace, local.as_ref()) {
            let value = attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(|error| malformed(&error))?;
            attributes.push((key, value.into_owned()));
        }
    }
    Ok(Node {
        space,
        name,
        attributes,
        children: Vec::new(),
        text: String::new(),
    })
}
