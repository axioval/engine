//! What the city objects' types are: the vocabulary of `CityJSON` 1.1 and
//! 2.0, which flattens `CityGML`'s, its abstract classes, and what objects of
//! a type mean to a check. The types `CityJSON` has no name for keep
//! `CityGML`'s: a relief feature, a track, a transportation complex, and
//! generic logical and unoccupied spaces.

use axioval_engine::ObjectNature;
use axioval_ir::measured::ObjectKind;

/// How a city object stands in space.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CityRole {
    /// Something built, installed or growing, occupying space: a building,
    /// a bridge, a tree.
    Material,
    /// A stretch of land or water, given by its surface: a parcel, a road,
    /// the terrain. A solid stated for one occupies space all the same.
    Land,
    /// A space inside a building or tunnel, enclosing air.
    Space,
    /// A group of other objects.
    Group,
}

/// Each type with its abstract class, its role and the finest kind it is.
const TYPES: &[(&str, &str, CityRole, Option<ObjectKind>)] = {
    use CityRole::{Group, Land, Material, Space};
    const PHYSICAL: Option<ObjectKind> = Some(ObjectKind::Physical);
    const SPATIAL: Option<ObjectKind> = Some(ObjectKind::Spatial);
    const ROOM: Option<ObjectKind> = Some(ObjectKind::Space);
    &[
        ("Bridge", "AbstractBridge", Material, PHYSICAL),
        ("BridgeConstructiveElement", "", Material, None),
        ("BridgeFurniture", "", Material, PHYSICAL),
        ("BridgeInstallation", "", Material, None),
        ("BridgePart", "AbstractBridge", Material, PHYSICAL),
        ("BridgeRoom", "", Space, ROOM),
        ("Building", "AbstractBuilding", Material, PHYSICAL),
        ("BuildingConstructiveElement", "", Material, None),
        ("BuildingFurniture", "", Material, PHYSICAL),
        ("BuildingInstallation", "", Material, None),
        ("BuildingPart", "AbstractBuilding", Material, PHYSICAL),
        ("BuildingRoom", "", Space, ROOM),
        ("BuildingStorey", "", Space, Some(ObjectKind::Storey)),
        ("BuildingUnit", "", Space, SPATIAL),
        ("CityFurniture", "", Material, PHYSICAL),
        ("CityObjectGroup", "", Group, Some(ObjectKind::Abstract)),
        ("GenericCityObject", "", Material, None),
        ("GenericLogicalSpace", "", Space, SPATIAL),
        ("GenericUnoccupiedSpace", "", Space, SPATIAL),
        ("LandUse", "", Land, SPATIAL),
        ("OtherConstruction", "", Material, None),
        ("PlantCover", "", Land, SPATIAL),
        ("Railway", "AbstractTransportationSpace", Land, SPATIAL),
        ("ReliefFeature", "", Land, SPATIAL),
        ("Road", "AbstractTransportationSpace", Land, SPATIAL),
        ("SolitaryVegetationObject", "", Material, PHYSICAL),
        ("TINRelief", "", Land, SPATIAL),
        ("Track", "AbstractTransportationSpace", Land, SPATIAL),
        (
            "TransportSquare",
            "AbstractTransportationSpace",
            Land,
            SPATIAL,
        ),
        (
            "TransportationComplex",
            "AbstractTransportationSpace",
            Land,
            SPATIAL,
        ),
        ("Tunnel", "AbstractTunnel", Material, PHYSICAL),
        ("TunnelConstructiveElement", "", Material, None),
        ("TunnelFurniture", "", Material, PHYSICAL),
        ("TunnelHollowSpace", "", Space, SPATIAL),
        ("TunnelInstallation", "", Material, None),
        ("TunnelPart", "AbstractTunnel", Material, PHYSICAL),
        ("WaterBody", "", Land, SPATIAL),
        ("Waterway", "AbstractTransportationSpace", Land, SPATIAL),
    ]
};

/// The class every city object is of.
const ROOT: &str = "AbstractCityObject";

fn row(kind: &str) -> Option<&'static (&'static str, &'static str, CityRole, Option<ObjectKind>)> {
    TYPES.iter().find(|(name, ..)| *name == kind)
}

/// Whether `kind` is a type of the vocabulary; an extension's (`+Name`) is
/// not.
pub(crate) fn is_known(kind: &str) -> bool {
    row(kind).is_some()
}

/// Whether `name` is a type or an abstract class.
pub(crate) fn is_class(name: &str) -> bool {
    !name.is_empty()
        && (name == ROOT
            || TYPES
                .iter()
                .any(|(kind, class, ..)| *kind == name || *class == name))
}

/// Whether objects of the known type `kind` are `ancestor`s.
pub(crate) fn is_a(kind: &str, ancestor: &str) -> bool {
    kind == ancestor
        || ancestor == ROOT
        || row(kind).is_some_and(|(_, class, ..)| *class == ancestor)
}

/// How objects of `kind` stand in space. One of an extension's type may be
/// anything, so it counts as occupying it.
pub(crate) fn role(kind: &str) -> CityRole {
    row(kind).map_or(CityRole::Material, |(_, _, role, _)| *role)
}

/// What objects of `kind` are; `None` for one that may be anything.
pub(crate) fn nature(kind: &str) -> Option<ObjectNature> {
    if kind == "GenericCityObject" {
        return None;
    }
    row(kind).map(|(_, _, role, _)| match role {
        CityRole::Material => ObjectNature::Physical,
        CityRole::Land | CityRole::Space => ObjectNature::Spatial,
        CityRole::Group => ObjectNature::Abstract,
    })
}

/// The finest kind objects of `kind` are, where the type states it.
pub(crate) fn object_kind(kind: &str) -> Option<ObjectKind> {
    row(kind).and_then(|(.., kind)| *kind)
}

/// Whether a child of `kind` is part of its parent's body: a part, an
/// installation (a balcony, a chimney) or a constructive element. Rooms,
/// storeys and furniture lie inside it.
pub(crate) fn is_part(kind: &str) -> bool {
    ["Part", "Installation", "ConstructiveElement"]
        .iter()
        .any(|end| kind.ends_with(end))
        && is_known(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_have_their_abstract_classes() {
        assert!(is_a("Building", "AbstractBuilding") && is_a("BuildingPart", "AbstractBuilding"));
        assert!(!is_a("BuildingRoom", "AbstractBuilding"));
        assert!(is_a("Road", "AbstractCityObject") && is_a("Road", "Road"));
        assert!(!is_a("Road", ""));
        assert!(is_class("AbstractTunnel") && !is_class("IfcWall") && !is_class(""));
    }

    #[test]
    fn an_extension_type_may_be_anything_and_occupies_space() {
        assert_eq!(nature("+NoiseBarrier"), None);
        assert_eq!(role("+NoiseBarrier"), CityRole::Material);
        assert!(!is_part("+OddPart") && is_part("TunnelInstallation"));
    }
}
