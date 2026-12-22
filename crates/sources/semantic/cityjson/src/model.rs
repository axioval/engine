//! A `CityJSON` file read and checked: its objects, how they belong
//! together, and their geometry as polygons of vertex indices.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::{Map, Value};
use thiserror::Error;

use crate::decimal::Axis;
use crate::geometry::{Lod, Polygon, Source, Stated, StatedKind};
use crate::json;

/// The most bytes a file may hold: 256 MiB, as a terrain surface's.
pub const MAX_BYTES: usize = 256 << 20;

/// Why a `CityJSON` file is refused.
#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum CityJsonError {
    /// The file is larger than [`MAX_BYTES`].
    #[error("the CityJSON file holds {0} bytes, more than the {MAX_BYTES} read")]
    TooLarge(usize),
    /// The file is no JSON, or a member is not what the specification says.
    #[error("the CityJSON file is malformed: {0}")]
    Malformed(String),
    /// The JSON is no `CityJSON` object of a version read.
    #[error("{0}")]
    Unsupported(String),
    /// The source identity is blank.
    #[error("invalid CityJSON source identity: {0}")]
    Identity(String),
    /// The evidence session could not be constructed.
    #[error("failed to construct the evidence session: {0}")]
    Session(String),
}

/// The versions read, which name the same city objects and geometry (2.0
/// adds `GenericCityObject`).
const VERSIONS: [&str; 2] = ["1.1", "2.0"];

/// One city object as the file states it.
#[derive(Clone, Debug)]
pub(crate) struct Object {
    pub(crate) kind: String,
    pub(crate) attributes: Map<String, Value>,
    pub(crate) geometry: Vec<Stated>,
}

/// A `CityJSON` file read and checked ([`read_city_json`]).
///
/// Every vertex index names a vertex, every parent and child names an
/// object, and no object is its own ancestor.
#[derive(Debug)]
pub struct CityJson {
    pub(crate) version: &'static str,
    pub(crate) axes: [Axis; 3],
    pub(crate) reference_system: Option<String>,
    pub(crate) objects: BTreeMap<String, Object>,
    /// Each object's children, from its own list and its children's
    /// `parents`.
    pub(crate) children: BTreeMap<String, BTreeSet<String>>,
    pub(crate) parents: BTreeMap<String, BTreeSet<String>>,
    /// Parent and child of every relation only one of the two states.
    pub(crate) one_sided: Vec<(String, String)>,
    pub(crate) vertices: Vec<[i64; 3]>,
    pub(crate) templates: Vec<Stated>,
    pub(crate) template_vertices: Vec<[f64; 3]>,
    /// Whether some geometry states a texture or a material, which are not
    /// read.
    pub(crate) appearance: bool,
}

/// Whether `bytes` are JSON, as a `CityJSON` file is and no serialization
/// of IFC read here: the first character that is no space is a `{`.
#[must_use]
pub fn is_city_json(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    bytes.trim_ascii_start().first() == Some(&b'{')
}

fn malformed(what: impl fmt::Display) -> CityJsonError {
    CityJsonError::Malformed(what.to_string())
}

/// Reads a `CityJSON` 1.1 or 2.0 file.
///
/// # Errors
///
/// A file larger than [`MAX_BYTES`], not JSON, of another type or version;
/// a member that is not what the specification says; two objects with one
/// id; a parent or child that names no object, or one that is its own
/// ancestor; a vertex index past the vertices; a ring of fewer than three
/// vertices; a scale that is not positive.
pub fn read_city_json(bytes: &[u8]) -> Result<CityJson, CityJsonError> {
    if bytes.len() > MAX_BYTES {
        return Err(CityJsonError::TooLarge(bytes.len()));
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let version = version(bytes)?;
    let file: json::File = serde_json::from_slice(bytes).map_err(malformed)?;
    let transform = |axis: usize| {
        Axis::new(file.transform.scale[axis], file.transform.translate[axis]).ok_or_else(|| {
            malformed(format!(
                "`transform` scales axis {axis} by {}; a scale must be positive",
                file.transform.scale[axis]
            ))
        })
    };
    let axes = [transform(0)?, transform(1)?, transform(2)?];
    let templates = file.templates.unwrap_or_default();
    let mut appearance = false;
    let mut read_all = |of: &str,
                        geometries: Vec<json::Geometry>,
                        (vertices, templates): (usize, Option<usize>)|
     -> Result<Vec<Stated>, CityJsonError> {
        geometries
            .into_iter()
            .enumerate()
            .map(|(index, geometry)| {
                appearance |= geometry.texture.is_some() || geometry.material.is_some();
                stated(geometry, vertices, templates)
                    .map_err(|why| malformed(format!("geometry {index} of {of}: {why}")))
            })
            .collect()
    };
    let read_templates = read_all(
        "`geometry-templates`",
        templates.templates,
        (templates.vertices.len(), None),
    )?;
    let mut objects = BTreeMap::new();
    let mut declared = (BTreeMap::new(), BTreeMap::new());
    for (id, object) in file.objects.0 {
        if id.trim().is_empty() || object.kind.trim().is_empty() {
            return Err(malformed(format!(
                "the city object `{id}` has a blank id or type"
            )));
        }
        let geometry = read_all(
            &format!("`{id}`"),
            object.geometry,
            (file.vertices.len(), Some(read_templates.len())),
        )?;
        declared.0.insert(id.clone(), object.children);
        declared.1.insert(id.clone(), object.parents);
        objects.insert(
            id,
            Object {
                kind: object.kind,
                attributes: object.attributes.0,
                geometry,
            },
        );
    }
    let family = Family::of(&objects, &declared.0, &declared.1)?;
    Ok(CityJson {
        version,
        axes,
        reference_system: file
            .metadata
            .and_then(|metadata| metadata.reference_system)
            .filter(|name| !name.trim().is_empty()),
        objects,
        children: family.children,
        parents: family.parents,
        one_sided: family.one_sided,
        vertices: file.vertices,
        templates: read_templates,
        template_vertices: templates.vertices,
        appearance,
    })
}

/// The file's version, one of [`VERSIONS`].
fn version(bytes: &[u8]) -> Result<&'static str, CityJsonError> {
    let header: json::Header = serde_json::from_slice(bytes).map_err(malformed)?;
    match header.kind.as_deref() {
        Some("CityJSON") => {}
        Some(other) => {
            return Err(CityJsonError::Unsupported(format!(
                "the JSON is a `{other}`, not a `CityJSON` object"
            )));
        }
        None => {
            return Err(CityJsonError::Unsupported(
                "the JSON states no `type`, so it is no `CityJSON` object".into(),
            ));
        }
    }
    let stated = match &header.version {
        Some(Value::String(version)) => version.clone(),
        Some(other) => other.to_string(),
        None => return Err(malformed("the file states no `version`")),
    };
    VERSIONS
        .into_iter()
        .find(|version| *version == stated)
        .ok_or_else(|| {
            CityJsonError::Unsupported(format!(
                "CityJSON version {stated} is not read; versions {} are",
                VERSIONS.join(" and ")
            ))
        })
}

/// Who belongs to whom.
struct Family {
    children: BTreeMap<String, BTreeSet<String>>,
    parents: BTreeMap<String, BTreeSet<String>>,
    one_sided: Vec<(String, String)>,
}

impl Family {
    /// The relations of either side's list, each naming an object, none
    /// leading back to its start.
    fn of(
        objects: &BTreeMap<String, Object>,
        children: &BTreeMap<String, Vec<String>>,
        parents: &BTreeMap<String, Vec<String>>,
    ) -> Result<Self, CityJsonError> {
        let known = |id: &str, role: &str, of: &str| {
            objects
                .contains_key(id)
                .then_some(())
                .ok_or_else(|| malformed(format!("`{of}` names the {role} `{id}`, no city object")))
        };
        // By (parent, child): whether the parent and the child state it.
        let mut edges: BTreeMap<(String, String), (bool, bool)> = BTreeMap::new();
        for (parent, list) in children {
            for child in list {
                known(child, "child", parent)?;
                edges.entry((parent.clone(), child.clone())).or_default().0 = true;
            }
        }
        for (child, list) in parents {
            for parent in list {
                known(parent, "parent", child)?;
                edges.entry((parent.clone(), child.clone())).or_default().1 = true;
            }
        }
        let mut family = Self {
            children: BTreeMap::new(),
            parents: BTreeMap::new(),
            one_sided: Vec::new(),
        };
        for ((parent, child), sides) in edges {
            if sides != (true, true) {
                family.one_sided.push((parent.clone(), child.clone()));
            }
            family
                .children
                .entry(parent.clone())
                .or_default()
                .insert(child.clone());
            family.parents.entry(child).or_default().insert(parent);
        }
        family.acyclic(objects)?;
        Ok(family)
    }

    /// Takes away objects without parents, then those left without any,
    /// until none is left: whatever stays lies on or below a cycle.
    fn acyclic(&self, objects: &BTreeMap<String, Object>) -> Result<(), CityJsonError> {
        let mut open: BTreeMap<&str, usize> = objects
            .keys()
            .map(|id| (id.as_str(), self.parents.get(id).map_or(0, BTreeSet::len)))
            .collect();
        let mut ready: Vec<&str> = open
            .iter()
            .filter(|(_, parents)| **parents == 0)
            .map(|(id, _)| *id)
            .collect();
        while let Some(id) = ready.pop() {
            open.remove(id);
            for child in self.children.get(id).into_iter().flatten() {
                if let Some(parents) = open.get_mut(child.as_str()) {
                    *parents -= 1;
                    if *parents == 0 {
                        ready.push(child);
                    }
                }
            }
        }
        // Climbing from any object left stays among them until one repeats.
        let Some(mut at) = open.keys().next().copied() else {
            return Ok(());
        };
        let mut seen = BTreeSet::new();
        while seen.insert(at) {
            at = self.parents[at]
                .iter()
                .find(|parent| open.contains_key(parent.as_str()))
                .map_or(at, String::as_str);
        }
        Err(malformed(format!("`{at}` is its own ancestor")))
    }
}

/// A geometry with its boundaries read to the depth its type has, every
/// index below `vertices`; `templates` is how many templates an instance
/// may name, `None` for a template itself.
fn stated(
    geometry: json::Geometry,
    vertices: usize,
    templates: Option<usize>,
) -> Result<Stated, String> {
    let lod = geometry
        .lod
        .as_deref()
        .map(|text| {
            Lod::parse(text)
                .ok_or_else(|| format!("its level of detail `{text}` is no `X` or `X.Y`"))
        })
        .transpose()?;
    let kind = match geometry.kind.as_str() {
        "MultiPoint" | "MultiLineString" => {
            let depth = usize::from(geometry.kind == "MultiLineString");
            visit(&geometry.boundaries, depth, vertices)?;
            StatedKind::Pointwise
        }
        "MultiSurface" | "CompositeSurface" => {
            StatedKind::Surfaces(surfaces(geometry.boundaries, vertices)?)
        }
        "Solid" => StatedKind::Solids(vec![solid(geometry.boundaries, vertices)?]),
        "MultiSolid" | "CompositeSolid" => StatedKind::Solids(
            list(geometry.boundaries, "a solid")?
                .into_iter()
                .map(|boundary| solid(boundary, vertices))
                .collect::<Result<_, _>>()?,
        ),
        "GeometryInstance" => {
            let templates = templates.ok_or("a template may not be an instance itself")?;
            let template = geometry
                .template
                .filter(|template| *template < templates)
                .ok_or("it names no template of the file")?;
            let reference = list(geometry.boundaries, "a reference point")?;
            let [json::Boundary::Index(at)] = reference.as_slice() else {
                return Err("an instance has exactly one reference point".into());
            };
            let at = index(*at, vertices)?;
            let matrix = geometry
                .matrix
                .ok_or("it states no `transformationMatrix`")?;
            #[allow(clippy::float_cmp)] // The affine row as written.
            let affine = matrix[12..] == [0.0, 0.0, 0.0, 1.0];
            if !affine || !matrix.iter().all(|value| value.is_finite()) {
                return Err("its `transformationMatrix` is not affine".into());
            }
            return Ok(Stated {
                lod,
                kind: StatedKind::Instance {
                    template,
                    at,
                    matrix,
                },
            });
        }
        other => return Err(format!("its type `{other}` is no CityJSON geometry")),
    };
    // Version 1.1 and 2.0 both require the level of every other geometry.
    if lod.is_none() {
        return Err("it states no level of detail (`lod`)".into());
    }
    Ok(Stated { lod, kind })
}

fn list(boundary: json::Boundary, of: &str) -> Result<Vec<json::Boundary>, String> {
    match boundary {
        json::Boundary::List(list) => Ok(list),
        json::Boundary::Index(index) => Err(format!(
            "its boundaries hold the index {index} where {of} is expected"
        )),
    }
}

fn index(index: u32, vertices: usize) -> Result<u32, String> {
    if (index as usize) < vertices {
        Ok(index)
    } else {
        Err(format!(
            "it names the vertex {index}, but there are {vertices}"
        ))
    }
}

/// Checks indices `depth` arrays below the outermost.
fn visit(boundary: &json::Boundary, depth: usize, vertices: usize) -> Result<(), String> {
    let json::Boundary::List(items) = boundary else {
        return Err("its boundaries are nested too little for its type".into());
    };
    for item in items {
        match item {
            json::Boundary::Index(at) if depth == 0 => {
                index(*at, vertices)?;
            }
            item if depth > 0 => visit(item, depth - 1, vertices)?,
            _ => return Err("its boundaries are nested too deeply for its type".into()),
        }
    }
    Ok(())
}

fn ring(boundary: json::Boundary, vertices: usize) -> Result<Vec<u32>, String> {
    let ring = list(boundary, "a ring")?
        .into_iter()
        .map(|item| match item {
            json::Boundary::Index(at) => index(at, vertices),
            json::Boundary::List(_) => {
                Err("its boundaries are nested too deeply for its type".into())
            }
        })
        .collect::<Result<Vec<u32>, String>>()?;
    if ring.len() < 3 {
        return Err(format!(
            "a ring has {} vertices, fewer than three",
            ring.len()
        ));
    }
    Ok(ring)
}

fn surfaces(boundary: json::Boundary, vertices: usize) -> Result<Vec<Polygon>, String> {
    list(boundary, "a surface")?
        .into_iter()
        .map(|surface| {
            let mut rings = list(surface, "a ring")?
                .into_iter()
                .map(|boundary| ring(boundary, vertices));
            Ok(Polygon {
                outer: rings.next().ok_or("a surface has no outer ring")??,
                holes: rings.collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

/// Every shell's surfaces: the outer shell's, then the inner ones'.
fn solid(boundary: json::Boundary, vertices: usize) -> Result<Vec<Polygon>, String> {
    let mut all = Vec::new();
    for shell in list(boundary, "a shell")? {
        all.extend(surfaces(shell, vertices)?);
    }
    Ok(all)
}

impl CityJson {
    /// The version the file states, `1.1` or `2.0`.
    #[must_use]
    pub fn version(&self) -> &str {
        self.version
    }

    /// The coordinate reference system the file names
    /// (`metadata.referenceSystem`), as written.
    #[must_use]
    pub fn reference_system(&self) -> Option<&str> {
        self.reference_system.as_deref()
    }

    /// The objects' ids with their types, in id order.
    pub fn objects(&self) -> impl Iterator<Item = (&str, &str)> {
        self.objects
            .iter()
            .map(|(id, object)| (id.as_str(), object.kind.as_str()))
    }

    /// The type of the object `id`, `None` for no object.
    #[must_use]
    pub fn kind(&self, id: &str) -> Option<&str> {
        self.objects.get(id).map(|object| object.kind.as_str())
    }

    /// The children of the object `id`, in id order.
    pub fn children(&self, id: &str) -> impl Iterator<Item = &str> {
        self.children
            .get(id)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }

    pub(crate) fn source(&self) -> Source<'_> {
        Source {
            axes: &self.axes,
            vertices: &self.vertices,
            templates: &self.templates,
            template_vertices: &self.template_vertices,
        }
    }
}
