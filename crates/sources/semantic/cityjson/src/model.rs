//! A `CityJSON` file read and checked into a [`CityModel`].

use axioval_ir::wording::Listed as _;
use std::collections::BTreeMap;
use std::fmt;

use axioval_city::{
    ATTRIBUTES, Attribute, CityModel, CityObject, CityParts, Format, Lod, Note, Polygon, Stated,
    StatedKind, Vertices,
};
use axioval_ir::PropertyValue;
use serde_json::Value;
use thiserror::Error;

use crate::{CITYJSON_SOURCE, json};

/// The most bytes a file may hold: 256 MiB, as a terrain surface's.
pub const MAX_BYTES: usize = 256 << 20;

/// Why a `CityJSON` file is refused.
#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum CityJsonError {
    /// The file is larger than [`MAX_BYTES`].
    #[error("{}", message!("the CityJSON file holds {value} bytes, more than the {MAX_BYTES} read", value = _0, MAX_BYTES))]
    TooLarge(usize),
    /// The file is no JSON, or a member is not what the specification says.
    #[error("{}", message!("the CityJSON file is malformed: {value}", value = _0))]
    Malformed(String),
    /// The JSON is no `CityJSON` object of a version read.
    #[error("{0}")]
    Unsupported(String),
    /// The evidence session could not be constructed.
    #[error("{}", message!("failed to construct the evidence session: {value}", value = _0))]
    Session(String),
}

/// The versions read, which name the same city objects and geometry (2.0
/// adds `GenericCityObject`).
const VERSIONS: [&str; 2] = ["1.1", "2.0"];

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
pub fn read_city_json(bytes: &[u8]) -> Result<CityModel, CityJsonError> {
    if bytes.len() > MAX_BYTES {
        return Err(CityJsonError::TooLarge(bytes.len()));
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let version = version(bytes)?;
    let file: json::File = serde_json::from_slice(bytes).map_err(malformed)?;
    if let Some(axis) = (0..3).find(|axis| {
        let scale = file.transform.scale[*axis];
        !(scale.is_finite() && scale > 0.0 && file.transform.translate[*axis].is_finite())
    }) {
        return Err(malformed(message!(
            "`transform` scales axis {axis} by {axis_2}; a scale must be positive",
            axis,
            axis_2 = file.transform.scale[axis]
        )));
    }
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
                stated(geometry, vertices, templates).map_err(|why| {
                    malformed(message!("geometry {index} of {of}: {why}", index, of, why))
                })
            })
            .collect()
    };
    let read_templates = read_all(
        "`geometry-templates`",
        templates.templates,
        (templates.vertices.len(), None),
    )?;
    let mut objects = BTreeMap::new();
    for (id, object) in file.objects.0 {
        let geometry = read_all(
            &format!("`{id}`"),
            object.geometry,
            (file.vertices.len(), Some(read_templates.len())),
        )?;
        let attributes = object
            .attributes
            .0
            .iter()
            .map(|(name, value)| ((ATTRIBUTES.to_owned(), name.clone()), attribute(value)))
            .collect();
        objects.insert(
            id,
            CityObject {
                kind: object.kind,
                attributes,
                geometry,
                children: object.children,
                parents: object.parents,
            },
        );
    }
    let mut notes = Vec::new();
    if appearance {
        notes.push(Note {
            code: "appearance-not-read".into(),
            message: "the file's textures and materials are not read".into(),
            locator: "appearance".into(),
        });
    }
    CityModel::new(CityParts {
        format: Format {
            name: "CityJSON",
            key: CITYJSON_SOURCE,
            version,
        },
        reference_system: file.metadata.and_then(|metadata| metadata.reference_system),
        objects,
        vertices: Vertices::Grid {
            scale: file.transform.scale,
            translate: file.transform.translate,
            steps: file.vertices,
        },
        templates: read_templates,
        template_vertices: templates.vertices,
        notes,
    })
    .map_err(malformed)
}

/// An attribute as a property: a scalar with its JSON type, a list of
/// scalars, an object as [`PropertyValue::Complex`] (it groups members and is
/// no value of its own). A list holding anything else cannot be carried.
fn attribute(value: &Value) -> Attribute {
    let read = match value {
        Value::Null => Ok(PropertyValue::Null),
        Value::Object(_) => Ok(PropertyValue::Complex),
        Value::Array(items) if items.is_empty() => Ok(PropertyValue::Null),
        Value::Array(items) => items
            .iter()
            .map(|item| scalar(item).map(|(value, _)| value))
            .collect::<Option<_>>()
            .map(PropertyValue::List)
            .ok_or_else(|| "is a list of other than plain values".to_owned()),
        value => scalar(value)
            .map(|(value, _)| value)
            .ok_or_else(|| "is no value".to_owned()),
    };
    Attribute {
        value: read,
        data_type: scalar(value).map(|(_, kind)| kind.to_owned()),
    }
}

/// A plain value and the type JSON gives it.
fn scalar(value: &Value) -> Option<(PropertyValue, &'static str)> {
    match value {
        Value::Bool(value) => Some((PropertyValue::Boolean(*value), "boolean")),
        Value::Number(number) => number
            .as_i64()
            .map(|value| (PropertyValue::Integer(value), "integer"))
            .or_else(|| {
                let kind = if number.is_f64() { "number" } else { "integer" };
                number
                    .as_f64()
                    .map(|value| (PropertyValue::Decimal(value), kind))
            }),
        Value::String(text) => Some((PropertyValue::String(text.clone()), "string")),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

/// The file's version, one of [`VERSIONS`].
fn version(bytes: &[u8]) -> Result<&'static str, CityJsonError> {
    let header: json::Header = serde_json::from_slice(bytes).map_err(malformed)?;
    match header.kind.as_deref() {
        Some("CityJSON") => {}
        Some(other) => {
            return Err(CityJsonError::Unsupported(message!(
                "the JSON is a `{other}`, not a `CityJSON` object",
                other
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
            CityJsonError::Unsupported(message!(
                "CityJSON version {stated} is not read; versions {listed} are",
                stated,
                listed = VERSIONS.listed(" and ")
            ))
        })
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
                .ok_or_else(|| message!("its level of detail `{text}` is no `X` or `X.Y`", text))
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
        other => {
            return Err(message!(
                "its type `{other}` is no CityJSON geometry",
                other
            ));
        }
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
        json::Boundary::Index(index) => Err(message!(
            "its boundaries hold the index {index} where {of} is expected",
            index,
            of
        )),
    }
}

fn index(index: u32, vertices: usize) -> Result<u32, String> {
    if (index as usize) < vertices {
        Ok(index)
    } else {
        Err(message!(
            "it names the vertex {index}, but there are {vertices}",
            index,
            vertices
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
        return Err(message!(
            "a ring has {ring} vertices, fewer than three",
            ring = ring.len()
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
