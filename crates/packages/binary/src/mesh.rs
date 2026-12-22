//! Meshes: a list of what is known of each, and two arrays per mesh.

use axioval_ir::ObjectId;
use serde::{Deserialize, Serialize};

use crate::{Container, Error, Kind, Source};

/// One object's triangles.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    /// The object whose shape it is.
    pub object: ObjectId,
    /// How far the triangles are from the shape.
    pub exactness: Exactness,
    /// Where the local frame of `positions` starts, in model metres: a
    /// vertex is at `origin + position`, component by component.
    pub origin: [f64; 3],
    /// The surface colour the model states, if any.
    pub colour: Option<Colour>,
    /// The vertices, in metres from `origin`.
    pub positions: Vec<[f64; 3]>,
    /// The triangles, each three indices into `positions`.
    pub triangles: Vec<[u32; 3]>,
}

/// How well a mesh stands for its object's shape.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Exactness {
    /// The triangles are the shape.
    Exact,
    /// No point of the triangles or the shape is farther than this from the
    /// other.
    Within {
        /// The bound, in metres.
        deviation_metres: f64,
    },
    /// The writer does not say. Never to be read as exact.
    Unstated,
}

/// A surface colour, each component from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Colour {
    /// Red, green and blue.
    pub rgb: [f64; 3],
    /// 0 is opaque; absent when the model does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transparency: Option<f64>,
}

/// What the mesh list says of the mesh at its place in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshInfo {
    /// See [`Mesh::object`].
    pub object: ObjectId,
    /// How many vertices the positions section holds.
    pub vertices: u32,
    /// How many triangles the triangles section holds.
    pub triangles: u32,
    /// See [`Mesh::exactness`].
    pub exactness: Exactness,
    /// See [`Mesh::origin`].
    pub origin: [f64; 3],
    /// See [`Mesh::colour`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<Colour>,
}

/// Bytes of one vertex, and of one triangle.
const VERTEX: u64 = 24;
const TRIANGLE: u64 = 12;

impl MeshInfo {
    /// What a list says of itself is right: checked on both ways.
    fn check(&self) -> Result<(), Error> {
        let wrong = |what: &str| {
            Err(Error::Contents(format!(
                "the mesh of {}: {what}",
                self.object
            )))
        };
        if let Exactness::Within { deviation_metres } = self.exactness
            && deviation_metres < 0.0
        {
            return wrong("its deviation is negative");
        }
        if let Some(colour) = &self.colour
            && !colour
                .rgb
                .iter()
                .chain(&colour.transparency)
                .all(|component| (0.0..=1.0).contains(component))
        {
            return wrong("its colour is not within 0 to 1");
        }
        Ok(())
    }
}

/// The list is in order of object, each once.
pub(crate) fn check_order<'a>(
    objects: impl IntoIterator<Item = &'a ObjectId>,
) -> Result<(), Error> {
    let mut last: Option<&ObjectId> = None;
    for object in objects {
        if last.is_some_and(|last| last >= object) {
            return Err(Error::Contents(format!(
                "the mesh of {object} is there twice or out of order"
            )));
        }
        last = Some(object);
    }
    Ok(())
}

impl Mesh {
    pub(crate) fn info(&self) -> Result<MeshInfo, Error> {
        let wrong = |what: &str| Error::Contents(format!("the mesh of {}: {what}", self.object));
        let count = |length: usize| {
            u32::try_from(length).map_err(|_| wrong("it has more vertices or triangles than 2^32"))
        };
        let info = MeshInfo {
            object: self.object.clone(),
            vertices: count(self.positions.len())?,
            triangles: count(self.triangles.len())?,
            exactness: self.exactness,
            origin: self.origin,
            colour: self.colour,
        };
        info.check()?;
        if !self.positions.iter().flatten().all(|c| c.is_finite()) {
            return Err(wrong("a position is not finite"));
        }
        if self.triangles.iter().flatten().any(|&i| i >= info.vertices) {
            return Err(wrong("a triangle names a vertex it does not have"));
        }
        Ok(info)
    }

    pub(crate) fn position_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.positions.len() * 24);
        for vertex in &self.positions {
            for component in vertex {
                bytes.extend_from_slice(&component.to_le_bytes());
            }
        }
        bytes
    }

    pub(crate) fn triangle_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.triangles.len() * 12);
        for triangle in &self.triangles {
            for index in triangle {
                bytes.extend_from_slice(&index.to_le_bytes());
            }
        }
        bytes
    }
}

/// `bytes`, a whole number of rows, as three little-endian numbers each.
fn rows<const N: usize, T>(bytes: &[u8], number: impl Fn([u8; N]) -> T) -> Vec<[T; 3]> {
    let read = |row: &[u8], index: usize| {
        let mut raw = [0; N];
        raw.copy_from_slice(&row[index * N..(index + 1) * N]);
        number(raw)
    };
    bytes
        .chunks_exact(3 * N)
        .map(|row| [read(row, 0), read(row, 1), read(row, 2)])
        .collect()
}

impl<S: Source> Container<S> {
    /// What is known of each mesh, in order of object; none in a file
    /// without meshes. No coordinate is read.
    ///
    /// # Errors
    ///
    /// When the list is damaged or does not agree with the section table.
    pub fn meshes(&self) -> Result<Vec<MeshInfo>, Error> {
        let (positions, triangles) = (self.count(Kind::Positions), self.count(Kind::Triangles));
        let infos: Vec<MeshInfo> = match self.section(Kind::Meshes, 0) {
            Some(section) => self.document(section)?,
            None if positions == 0 && triangles == 0 => return Ok(Vec::new()),
            None => {
                return Err(Error::malformed(
                    "the file holds meshes and no list of them",
                ));
            }
        };
        if infos.len() as u64 != u64::from(positions) || positions != triangles {
            return Err(Error::malformed(
                "the mesh list and the mesh sections differ in number",
            ));
        }
        check_order(infos.iter().map(|info| &info.object))?;
        for (ordinal, info) in (0..positions).zip(&infos) {
            info.check()?;
            let length = |kind| self.section(kind, ordinal).map(|section| section.length);
            if length(Kind::Positions) != Some(u64::from(info.vertices) * VERTEX)
                || length(Kind::Triangles) != Some(u64::from(info.triangles) * TRIANGLE)
            {
                return Err(Error::malformed(format!(
                    "the sections of mesh {ordinal} are not as long as the mesh list states"
                )));
            }
        }
        Ok(infos)
    }

    /// The mesh `info` speaks of, at its place `ordinal` in
    /// [`Container::meshes`]; no other mesh is read.
    ///
    /// To use the arrays in place, take the bytes of the sections
    /// [`Kind::Positions`] and [`Kind::Triangles`] at `ordinal`.
    ///
    /// # Errors
    ///
    /// When a section is damaged, a position is not finite or a triangle
    /// names a vertex that is not there.
    pub fn mesh(&self, ordinal: u32, info: &MeshInfo) -> Result<Mesh, Error> {
        let section = |kind: Kind| {
            self.section(kind, ordinal)
                .ok_or_else(|| Error::Missing(format!("mesh {ordinal}")))
        };
        let positions = self.bytes(section(Kind::Positions)?)?;
        let triangles = self.bytes(section(Kind::Triangles)?)?;
        if positions.len() as u64 != u64::from(info.vertices) * VERTEX
            || triangles.len() as u64 != u64::from(info.triangles) * TRIANGLE
        {
            return Err(Error::malformed(format!(
                "mesh {ordinal} is not the one of {}",
                info.object
            )));
        }
        let mesh = Mesh {
            object: info.object.clone(),
            exactness: info.exactness,
            origin: info.origin,
            colour: info.colour,
            positions: rows(&positions, f64::from_le_bytes),
            triangles: rows(&triangles, u32::from_le_bytes),
        };
        mesh.info()?;
        Ok(mesh)
    }
}
