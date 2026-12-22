//! A city model as an adapter read it: its objects, how they belong
//! together, and their geometry as polygons of vertex indices.

use std::collections::{BTreeMap, BTreeSet};

use axioval_ir::PropertyValue;

use crate::geometry::{Coordinates, Polygon, Stated, StatedKind, Vertices};

/// The format a model was read from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Format {
    /// Its name as a message writes it: `CityJSON`.
    pub name: &'static str,
    /// The system of its sources' identities, before every evidence locator
    /// and integrity code: `cityjson`.
    pub key: &'static str,
    /// The version the file states: `2.0`.
    pub version: &'static str,
}

/// One attribute of a city object.
#[derive(Clone, Debug, PartialEq)]
pub struct Attribute {
    /// Its value, or why it cannot be carried, put after the attribute's
    /// name.
    pub value: Result<PropertyValue, String>,
    /// The type the file's vocabulary gives the value, if any.
    pub data_type: Option<String>,
}

/// One city object as a file states it.
#[derive(Clone, Debug, Default)]
pub struct CityObject {
    /// Its type, as `CityJSON` names it (`BuildingPart`); an extension's
    /// begins with `+`.
    pub kind: String,
    /// Its attributes by property set and name.
    pub attributes: BTreeMap<(String, String), Attribute>,
    /// Its geometries.
    pub geometry: Vec<Stated>,
    /// The children it names, by id.
    pub children: Vec<String>,
    /// The parents it names, by id.
    pub parents: Vec<String>,
}

/// Something an adapter does not read or reads with a doubt, reported as an
/// integrity warning.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Note {
    /// The integrity code after the format's key: `appearance-not-read`.
    pub code: String,
    /// What it is.
    pub message: String,
    /// Where it is, within the file.
    pub locator: String,
}

/// Everything an adapter read from a file, for [`CityModel::new`] to check.
#[derive(Clone, Debug)]
pub struct CityParts {
    /// The format.
    pub format: Format,
    /// The coordinate reference system the file names, as written.
    pub reference_system: Option<String>,
    /// The objects by id.
    pub objects: BTreeMap<String, CityObject>,
    /// The vertices the objects' geometries index.
    pub vertices: Vertices,
    /// The geometries instances place, none an instance itself.
    pub templates: Vec<Stated>,
    /// The vertices the templates index.
    pub template_vertices: Vec<[f64; 3]>,
    /// What is not read.
    pub notes: Vec<Note>,
}

/// A city model read and checked.
///
/// Every index names a vertex or a template, every parent and child an
/// object, and no object is its own ancestor.
#[derive(Debug)]
pub struct CityModel {
    pub(crate) format: Format,
    pub(crate) reference_system: Option<String>,
    pub(crate) objects: BTreeMap<String, CityObject>,
    /// Each object's children, from its own list and its children's
    /// `parents`.
    pub(crate) children: BTreeMap<String, BTreeSet<String>>,
    pub(crate) parents: BTreeMap<String, BTreeSet<String>>,
    /// Parent and child of every relation only one of the two states.
    pub(crate) one_sided: Vec<(String, String)>,
    pub(crate) vertices: Coordinates,
    pub(crate) templates: Vec<Stated>,
    pub(crate) template_vertices: Vec<[f64; 3]>,
    pub(crate) notes: Vec<Note>,
}

impl CityModel {
    /// The model `parts` make.
    ///
    /// # Errors
    ///
    /// What is wrong, naming it: a blank id or type, a parent or child that
    /// is no object, an object that is its own ancestor, a scale that is not
    /// positive, an index past the vertices or templates, or an instance
    /// among the templates.
    pub fn new(mut parts: CityParts) -> Result<Self, String> {
        let vertices = Coordinates::of(parts.vertices)?;
        for (id, object) in &parts.objects {
            if id.trim().is_empty() || object.kind.trim().is_empty() {
                return Err(message!(
                    "the city object `{id}` has a blank id or type",
                    id
                ));
            }
            for geometry in &object.geometry {
                check(geometry, vertices.len(), Some(parts.templates.len()))
                    .map_err(|why| message!("a geometry of `{id}`: {why}", id, why))?;
            }
        }
        for template in &parts.templates {
            check(template, parts.template_vertices.len(), None)
                .map_err(|why| message!("a template: {why}", why))?;
        }
        let mut children = BTreeMap::new();
        let mut parents = BTreeMap::new();
        for (id, object) in &mut parts.objects {
            children.insert(id.clone(), std::mem::take(&mut object.children));
            parents.insert(id.clone(), std::mem::take(&mut object.parents));
        }
        let family = Family::of(&parts.objects, &children, &parents)?;
        Ok(Self {
            format: parts.format,
            reference_system: parts
                .reference_system
                .filter(|name| !name.trim().is_empty()),
            objects: parts.objects,
            children: family.children,
            parents: family.parents,
            one_sided: family.one_sided,
            vertices,
            templates: parts.templates,
            template_vertices: parts.template_vertices,
            notes: parts.notes,
        })
    }

    /// The format the model was read from.
    #[must_use]
    pub fn format(&self) -> &Format {
        &self.format
    }

    /// The coordinate reference system the file names, as written.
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
}

/// Whether every index of `geometry` is below `vertices`, and an instance
/// one of `templates`, `None` where none may stand.
fn check(geometry: &Stated, vertices: usize, templates: Option<usize>) -> Result<(), String> {
    let within = |index: u32| {
        if (index as usize) < vertices {
            Ok(())
        } else {
            Err(message!(
                "it names the vertex {index}, but there are {vertices}",
                index,
                vertices
            ))
        }
    };
    let polygons = |polygons: &[Polygon]| {
        polygons
            .iter()
            .flat_map(Polygon::rings)
            .flatten()
            .try_for_each(|index| within(*index))
    };
    match &geometry.kind {
        StatedKind::Pointwise | StatedKind::Unread(_) => Ok(()),
        StatedKind::Surfaces(surfaces) => polygons(surfaces),
        StatedKind::Solids(solids) => solids.iter().try_for_each(|solid| polygons(solid)),
        StatedKind::Instance { template, at, .. } => {
            within(*at)?;
            if templates.is_some_and(|templates| *template < templates) {
                Ok(())
            } else {
                Err("it names no template of the file".into())
            }
        }
    }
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
        objects: &BTreeMap<String, CityObject>,
        children: &BTreeMap<String, Vec<String>>,
        parents: &BTreeMap<String, Vec<String>>,
    ) -> Result<Self, String> {
        let known = |id: &str, role: &str, of: &str| {
            objects.contains_key(id).then_some(()).ok_or_else(|| {
                message!(
                    "`{of}` names the {role} `{id}`, no city object",
                    of,
                    role,
                    id
                )
            })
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
    fn acyclic(&self, objects: &BTreeMap<String, CityObject>) -> Result<(), String> {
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
        Err(message!("`{at}` is its own ancestor", at))
    }
}
