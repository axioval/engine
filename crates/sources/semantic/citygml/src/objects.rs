//! City objects as features of the document, named as `CityJSON` names them.
//!
//! `CityGML` nests a building's parts, installations and rooms in it, and its
//! walls and roofs as features of their own. The first are objects here, the
//! second its bounding surfaces: their faces are the object's where it states
//! no solid, or lie beside it.

use std::collections::{BTreeMap, HashMap, HashSet};

use axioval_city::{CityObject, Lod, Note, Stated, StatedKind};

use crate::attributes;
use crate::geometry::{Levels, Reader, Unread};
use crate::xml::{Key, Module, Node, Space};

/// The object type of a feature element, `None` for one that is no city
/// object. Interior installations are installations, as `CityJSON` has them.
fn kind(node: &Node) -> Option<&'static str> {
    let Space::City(module) = node.space else {
        return None;
    };
    Some(match (module, &*node.name) {
        (Module::Building, "Building") => "Building",
        (Module::Building, "BuildingPart") => "BuildingPart",
        (Module::Building, "BuildingInstallation" | "IntBuildingInstallation") => {
            "BuildingInstallation"
        }
        (Module::Building, "BuildingFurniture") => "BuildingFurniture",
        (Module::Building, "Room" | "BuildingRoom") => "BuildingRoom",
        (Module::Building, "BuildingConstructiveElement") => "BuildingConstructiveElement",
        (Module::Building, "BuildingUnit") => "BuildingUnit",
        (Module::Building, "Storey") => "BuildingStorey",
        (Module::Bridge, "Bridge") => "Bridge",
        (Module::Bridge, "BridgePart") => "BridgePart",
        (Module::Bridge, "BridgeInstallation" | "IntBridgeInstallation") => "BridgeInstallation",
        (Module::Bridge, "BridgeConstructionElement" | "BridgeConstructiveElement") => {
            "BridgeConstructiveElement"
        }
        (Module::Bridge, "BridgeRoom") => "BridgeRoom",
        (Module::Bridge, "BridgeFurniture") => "BridgeFurniture",
        (Module::Tunnel, "Tunnel") => "Tunnel",
        (Module::Tunnel, "TunnelPart") => "TunnelPart",
        (Module::Tunnel, "TunnelInstallation" | "IntTunnelInstallation") => "TunnelInstallation",
        (Module::Tunnel, "HollowSpace") => "TunnelHollowSpace",
        (Module::Tunnel, "TunnelFurniture") => "TunnelFurniture",
        (Module::Tunnel, "TunnelConstructiveElement") => "TunnelConstructiveElement",
        (Module::Construction, "OtherConstruction") => "OtherConstruction",
        (Module::Transportation, "Waterway") => "Waterway",
        (Module::Transportation, "Road") => "Road",
        (Module::Transportation, "Railway") => "Railway",
        (Module::Transportation, "Square") => "TransportSquare",
        (Module::Transportation, "Track") => "Track",
        (Module::Transportation, "TransportationComplex") => "TransportationComplex",
        (Module::Relief, "ReliefFeature") => "ReliefFeature",
        (Module::Relief, "TINRelief") => "TINRelief",
        (Module::WaterBody, "WaterBody") => "WaterBody",
        (Module::Vegetation, "SolitaryVegetationObject") => "SolitaryVegetationObject",
        (Module::Vegetation, "PlantCover") => "PlantCover",
        (Module::LandUse, "LandUse") => "LandUse",
        (Module::CityFurniture, "CityFurniture") => "CityFurniture",
        (Module::Generics, "GenericCityObject" | "GenericOccupiedSpace") => "GenericCityObject",
        (Module::Generics, "GenericUnoccupiedSpace") => "GenericUnoccupiedSpace",
        (Module::Generics, "GenericLogicalSpace") => "GenericLogicalSpace",
        (Module::CityObjectGroup, "CityObjectGroup") => "CityObjectGroup",
        _ => return None,
    })
}

/// Properties holding features that are no parts of the object: relations to
/// other objects, and what bounds it.
const NO_CHILDREN: &[&str] = &[
    "boundedBy",
    "featureMember",
    "generalizesTo",
    "opening",
    "parent",
    "relatedTo",
];

/// Whether a feature is a space of air over a road: version 3.0 bounds it
/// below by the road's surfaces, and gives it a volume no part of the road.
fn is_air(node: &Node) -> bool {
    matches!(
        &*node.name,
        "TrafficSpace" | "AuxiliaryTrafficSpace" | "ClearanceSpace"
    )
}

/// Whether a feature bounds an object, or holds what does: a wall, a roof, a
/// door, a stretch of road.
fn bounds(node: &Node) -> bool {
    matches!(node.space, Space::City(_))
        && (node.name.ends_with("Surface")
            || matches!(
                &*node.name,
                "Door"
                    | "Window"
                    | "TrafficArea"
                    | "AuxiliaryTrafficArea"
                    | "Marking"
                    | "Section"
                    | "Intersection"
            )
            || is_air(node))
}

/// The level of detail a property's name states, and what it calls the
/// geometry: `lod2MultiSurface` is level 2 and `MultiSurface`.
fn level(name: &str) -> Option<(Lod, &str)> {
    let rest = name.strip_prefix("lod")?;
    let digit = rest
        .get(..1)
        .filter(|digit| matches!(*digit, "0" | "1" | "2" | "3" | "4"))?;
    Some((Lod::parse(digit)?, &rest[1..]))
}

/// Every object read, with what is not.
#[derive(Default)]
pub(crate) struct Read {
    pub(crate) objects: BTreeMap<String, CityObject>,
    pub(crate) notes: Vec<Note>,
}

/// The objects of the document `root`.
pub(crate) fn read<'a>(root: &'a Node, reader: &mut Reader<'a>) -> Result<Read, String> {
    let mut found = Vec::new();
    let mut notes = Vec::new();
    find(root, &mut String::new(), &mut found, &mut notes);
    let ids: HashMap<*const Node, String> = found
        .iter()
        .map(|(node, id, _)| (std::ptr::from_ref(*node), id.clone()))
        .collect();
    let mut objects: BTreeMap<String, CityObject> = BTreeMap::new();
    let mut parents: Vec<(String, String)> = Vec::new();
    for (node, id, kind) in found {
        let children = children(node, reader, &ids)?;
        parents.extend(children.iter().map(|child| (child.clone(), id.clone())));
        let mut geometry = geometry(node, reader)
            .map_err(|why| message!("the geometry of `{id}`: {why}", id, why))?;
        if geometry.is_empty() && kind.starts_with('+') && holds_geometry(node) {
            geometry.push(Stated {
                lod: None,
                kind: StatedKind::Unread(
                    "its geometry is stated as an extension does, which is not read".into(),
                ),
            });
        }
        let object = CityObject {
            kind,
            attributes: attributes::read(node),
            geometry,
            children,
            parents: Vec::new(),
        };
        if objects.insert(id.clone(), object).is_some() {
            return Err(message!("two city objects have the id `{id}`", id));
        }
    }
    // Only the parent states a part, so the part states it here too: the
    // relation has no second side that could be missing.
    for (child, parent) in parents {
        if let Some(object) = objects.get_mut(&child) {
            object.parents.push(parent);
        }
    }
    Ok(Read { objects, notes })
}

/// Every city object below `node` with its id and type, in document order.
/// An object without `gml:id` is told by its place, which no id can be: an
/// id has no `/`.
fn find<'a>(
    node: &'a Node,
    path: &mut String,
    found: &mut Vec<(&'a Node, String, String)>,
    notes: &mut Vec<Note>,
) {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for child in &node.children {
        let count = counts.entry(&child.name).or_default();
        *count += 1;
        let length = path.len();
        path.push('/');
        path.push_str(&child.name);
        path.push('[');
        path.push_str(&count.to_string());
        path.push(']');
        let extension = child.space == Space::Other && &*node.name == "cityObjectMember";
        let kind = match kind(child) {
            Some(kind) => Some(kind.to_owned()),
            None if extension => Some(format!("+{}", child.name)),
            None => None,
        };
        if let Some(kind) = kind {
            let id = child.attribute(Key::Id).map_or_else(
                || {
                    notes.push(Note {
                        code: "object-without-id".into(),
                        message: message!("a {kind} has no `gml:id`; it is named by its place, `{path}`, which another export may change", kind, path),
                        locator: path.clone(),
                    });
                    path.clone()
                },
                str::to_owned,
            );
            found.push((child, id, kind));
        } else if &*node.name == "cityObjectMember" || child.space == Space::City(Module::Unread) {
            // One note for each kind: a time series may have thousands.
            let message = message!("no `{name}` is read", name = child.name);
            if !notes.iter().any(|note| note.message == message) {
                notes.push(Note {
                    code: "feature-not-read".into(),
                    message,
                    locator: path.clone(),
                });
            }
        } else if &*node.name == "reliefComponent" {
            notes.push(Note {
                code: "relief-not-read".into(),
                message: message!(
                    "a `{name}` is not read; of a terrain, its `TINRelief` is",
                    name = child.name
                ),
                locator: path.clone(),
            });
        }
        // Nothing within a geometry is a feature, nor within one not read.
        if (child.space != Space::Gml && child.space != Space::City(Module::Unread))
            || &*child.name == "featureMember"
        {
            find(child, path, found, notes);
        }
        path.truncate(length);
    }
}

/// Whether any GML geometry lies below `node`.
fn holds_geometry(node: &Node) -> bool {
    node.children.iter().any(|child| {
        (child.space == Space::Gml
            && (child.name.ends_with("Surface")
                || child.name.ends_with("Solid")
                || matches!(&*child.name, "Polygon" | "Tin" | "MultiGeometry")))
            || holds_geometry(child)
    })
}

/// The element `property` refers to, if it holds none. What an extension's
/// property refers to is its own matter: one leading nowhere here is passed
/// over, never an error.
fn referred<'a>(property: &'a Node, reader: &Reader<'a>) -> Result<Option<&'a Node>, String> {
    if !property.children.is_empty() {
        return Ok(None);
    }
    match reader.target(property) {
        Err(_) if property.space == Space::Other => Ok(None),
        target => target,
    }
}

/// The ids of the objects `node`'s properties hold or refer to.
fn children<'a>(
    node: &'a Node,
    reader: &Reader<'a>,
    ids: &HashMap<*const Node, String>,
) -> Result<Vec<String>, String> {
    let mut children = Vec::new();
    let mut known = HashSet::new();
    for property in &node.children {
        if property.space == Space::Gml || NO_CHILDREN.contains(&&*property.name) {
            continue;
        }
        let referred = referred(property, reader)?;
        // Version 3.0 gives a member a role, which names it in turn.
        if let [role] = property.children.as_slice()
            && &*role.name == "Role"
        {
            for member in role
                .children
                .iter()
                .filter(|held| &*held.name == "groupMember")
            {
                let referred = self::referred(member, reader)?;
                for feature in member.children.iter().chain(referred) {
                    let id = ids.get(&std::ptr::from_ref(feature)).ok_or_else(|| {
                        message!(
                            "{label} has the member {label_2}, no city object",
                            label = node.label(),
                            label_2 = feature.label()
                        )
                    })?;
                    if known.insert(id) {
                        children.push(id.clone());
                    }
                }
            }
        }
        for feature in property.children.iter().chain(referred) {
            if let Some(id) = ids.get(&std::ptr::from_ref(feature))
                && known.insert(id)
            {
                children.push(id.clone());
            }
        }
        // A group must name objects: a member that is none is an error, not
        // a member left out.
        if &*property.name == "groupMember"
            && let Some(feature) = referred
            && !ids.contains_key(&std::ptr::from_ref(feature))
        {
            return Err(message!(
                "{label} has the member {label_2}, no city object",
                label = node.label(),
                label_2 = feature.label()
            ));
        }
    }
    Ok(children)
}

/// The geometries of the object `node`, its bounding surfaces' among them.
fn geometry<'a>(node: &'a Node, reader: &mut Reader<'a>) -> Result<Vec<Stated>, String> {
    let mut levels = Levels::default();
    own(node, reader, &mut levels.own)?;
    bounding(node, reader, &mut levels).map_err(|why| match why {
        Unread::Malformed(why) | Unread::Kind(why) => why,
    })?;
    Ok(levels.finish())
}

/// The geometries a feature's own properties state.
fn own<'a>(
    node: &'a Node,
    reader: &mut Reader<'a>,
    stated: &mut Vec<Stated>,
) -> Result<(), String> {
    for property in &node.children {
        let (lod, what) = if let Some((lod, what)) = level(&property.name) {
            (Some(lod), what)
        } else if &*property.name == "pointCloud" {
            stated.push(Stated {
                lod: None,
                kind: StatedKind::Pointwise,
            });
            continue;
        } else if &*property.name == "tin" {
            // A terrain states its level beside its surface.
            let lod = node.child("lod").and_then(|lod| Lod::parse(lod.text()));
            (lod, "")
        } else {
            continue;
        };
        let read = if ["TerrainIntersection", "Network", "Curve", "Point"]
            .iter()
            .any(|lines| what.ends_with(lines))
        {
            Ok(vec![Stated {
                lod,
                kind: StatedKind::Pointwise,
            }])
        } else if what == "ImplicitRepresentation" {
            reader.implicit(property, lod)
        } else {
            reader
                .property(property)
                .map(|kinds| kinds.into_iter().map(|kind| Stated { lod, kind }).collect())
        };
        match read {
            Ok(more) => stated.extend(more),
            Err(Unread::Kind(why)) => stated.push(Stated {
                lod,
                kind: StatedKind::Unread(why),
            }),
            Err(Unread::Malformed(why)) => return Err(why),
        }
    }
    Ok(())
}

/// The faces of every surface bounding `node`, and of the doors and windows
/// in them, by level of detail.
fn bounding<'a>(
    node: &'a Node,
    reader: &mut Reader<'a>,
    levels: &mut Levels,
) -> Result<(), Unread> {
    for property in &node.children {
        if property.space == Space::Gml {
            continue;
        }
        let referred = referred(property, reader).map_err(Unread::Malformed)?;
        for feature in property.children.iter().chain(referred) {
            if !bounds(feature) {
                continue;
            }
            reader.within(feature, |reader| {
                let mut stated = Vec::new();
                if !is_air(feature) {
                    own(feature, reader, &mut stated).map_err(Unread::Malformed)?;
                }
                for Stated { lod, kind } in stated {
                    match (lod, kind) {
                        (Some(lod), StatedKind::Surfaces(faces)) => {
                            levels.bounding.entry(lod).or_default().extend(faces);
                        }
                        (_, StatedKind::Pointwise) => {}
                        // A bounding surface that is not read may hold any
                        // face of the object.
                        (lod, kind) => levels.own.push(Stated { lod, kind }),
                    }
                }
                bounding(feature, reader, levels)
            })?;
        }
    }
    Ok(())
}
