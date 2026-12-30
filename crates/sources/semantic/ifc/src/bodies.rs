//! How an object's body is modelled, read as properties in [`BODY_SET`](axioval_ir::BODY_SET).
//!
//! The body is the product's `Body` representation (`ifc-geometry`'s
//! `select_shape_representation`), or for an `IfcOpeningElement` without one
//! the void its `Reference` representation states (#473), described by `ifc-geometry`'s
//! `body_description` (openbimrs/ifc#147): one entry per geometric item,
//! mapped items resolved, each with its kind and, for a swept-area solid,
//! its profile parameters, placement and path in world coordinates. Nothing
//! here re-reads item or profile slots; the description is the
//! one the geometry lowering itself is built from, so the facts and the
//! meshed body cannot disagree.
//!
//! Units come from the project's exact units (`ifc_properties::exact_unit`),
//! never from `ifc_geometry::units::resolve`. An unresolvable length unit
//! refuses the whole body; an unresolvable plane-angle unit refuses the
//! angles this adapter reads alone, and the geometry description itself
//! where the body holds one (a profile's slope).
//!
//! The description is all or nothing: an item it cannot read exactly refuses
//! the whole body rather than answering for part of it.
//!
//! An element with no body of its own whose parts (`IfcRelAggregates`)
//! carry one, as layered walls are exported, states theirs under `Parts.`
//! (#508): the items of every part, in the order the file lists the parts,
//! through parts that are such wholes themselves. It still has no body: its
//! `Count` stays absent. A part with neither a body nor parts, or whose body
//! is refused, refuses them all by its name.

use crate::library::Worded as _;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

use axioval_engine::PropertyResolutionError;
use axioval_ir::{PropertyValue, QuantityDimension};
use ifc_geometry::{
    BodyDescription, BodyItem, BodyKind, GeometryError, ProductShape, ProfileDescription,
    ProfileParameters, Representation, RepresentationPurpose, Slots, SweepPath, SweptDisk,
    SweptSolid, Transform, UnitScale, body_description, body_description_for, profile_outline,
};
use ifc_model::{EntityId, Model};
use ifc_properties::exact_unit;

use crate::attributes::AttributeValue;
use crate::relationships::{EdgeIndex, build_index};
use crate::release::Release;

/// One fact: its value and the locator detail that proves it, or why it is
/// refused.
type Fact = Result<(PropertyValue, String), PropertyResolutionError>;

/// Every fact of one object's body, keyed by the lower-case property name.
struct Facts {
    facts: BTreeMap<String, Fact>,
    /// Number of items, to tell an ambiguous unprefixed name from an absent one.
    items: usize,
}

/// One object's body facts, `None` without a body, or why they are refused.
type Read = Result<Option<Facts>, PropertyResolutionError>;

/// Answers [`BODY_SET`](axioval_ir::BODY_SET) requests for one model.
pub(crate) struct Bodies {
    release: Release,
    /// The project's units and each object's body facts, read once.
    /// Kept with the model, not in a check's derivation store (#443): read
    /// from the model alone, it is the same for every check of it.
    units: OnceLock<Result<Units, String>>,
    cache: Mutex<BTreeMap<EntityId, Arc<Read>>>,
    /// Each element's parts, and the facts of the parts of each element
    /// with no body of its own.
    parts: OnceLock<Result<EdgeIndex, String>>,
    wholes: Mutex<BTreeMap<EntityId, Arc<Read>>>,
}

/// What the names of the parts' facts start with, lower-cased.
const PARTS: &str = "parts.";

/// The project's units as exactly as they resolve.
#[derive(Clone)]
struct Units {
    scale: UnitScale,
    /// Why plane angles cannot be converted, when they cannot.
    angle: Option<String>,
}

impl Bodies {
    pub(crate) fn new(release: Release) -> Self {
        Self {
            release,
            units: OnceLock::new(),
            cache: Mutex::new(BTreeMap::new()),
            parts: OnceLock::new(),
            wholes: Mutex::new(BTreeMap::new()),
        }
    }

    /// Reads `name` in [`BODY_SET`](axioval_ir::BODY_SET) for `object`; `Ok(None)` is exact absence.
    pub(crate) fn resolve(
        &self,
        model: &Model,
        object: EntityId,
        name: &str,
    ) -> Result<Option<AttributeValue>, PropertyResolutionError> {
        let key = name.to_ascii_lowercase();
        let facts = if key.starts_with(PARTS) {
            self.part_facts(model, object)?
        } else {
            self.facts(model, object)?
        };
        let Some(facts) = facts.as_ref().as_ref().map_err(Clone::clone)? else {
            return Ok(None);
        };
        if let Some(fact) = facts.facts.get(&key) {
            let (value, detail) = fact.clone()?;
            return Ok(Some(AttributeValue { value, detail }));
        }
        // An unprefixed item name over several items names no one item.
        if facts.items > 1 && facts.facts.contains_key(&format!("item1.{key}")) {
            return Err(PropertyResolutionError::Conflicting(message!(
                "the body of {object} has {items} items; read `Item<n>.{name}` for one of them",
                object,
                items = facts.items,
                name
            )));
        }
        Ok(None)
    }

    fn facts(&self, model: &Model, object: EntityId) -> Result<Arc<Read>, PropertyResolutionError> {
        let mut cache = self.cache.lock().map_err(|_| {
            PropertyResolutionError::Unavailable("body cache lock is poisoned".into())
        })?;
        if let Some(known) = cache.get(&object) {
            return Ok(known.clone());
        }
        let facts = Arc::new(self.read(model, object));
        cache.insert(object, facts.clone());
        Ok(facts)
    }

    /// The facts of the parts making up `object`, `None` where it has a body
    /// of its own or no parts.
    fn part_facts(
        &self,
        model: &Model,
        object: EntityId,
    ) -> Result<Arc<Read>, PropertyResolutionError> {
        let mut cache = self.wholes.lock().map_err(|_| {
            PropertyResolutionError::Unavailable("body cache lock is poisoned".into())
        })?;
        if let Some(known) = cache.get(&object) {
            return Ok(known.clone());
        }
        let facts = Arc::new(self.read_parts(model, object));
        cache.insert(object, facts.clone());
        Ok(facts)
    }

    fn read(
        &self,
        model: &Model,
        object: EntityId,
    ) -> Result<Option<Facts>, PropertyResolutionError> {
        let units = self.units(model)?;
        Ok(self
            .describe(model, object, &units)?
            .map(|body| Facts::of(model, object, &body, &units)))
    }

    fn units(&self, model: &Model) -> Result<Units, PropertyResolutionError> {
        self.units
            .get_or_init(|| units(model))
            .clone()
            .map_err(PropertyResolutionError::Incomplete)
    }

    /// The body `object` states, `None` without one.
    fn describe(
        &self,
        model: &Model,
        object: EntityId,
        units: &Units,
    ) -> Result<Option<BodyDescription>, PropertyResolutionError> {
        let entity = model
            .get(object)
            .ok_or(PropertyResolutionError::InvalidRequest)?;
        if !self.release.schema.is_a(&entity.type_name, "IFCPRODUCT") {
            // Only products carry a shape.
            return Ok(None);
        }
        let refused = |error| geometry_error(error, units.angle.as_deref());
        let body = match body_description(model, &units.scale, object).map_err(refused)? {
            Some(body) => body,
            None if self.references_its_void(model, object, &entity.type_name) => {
                let void = body_description_for(
                    model,
                    &units.scale,
                    object,
                    RepresentationPurpose::Reference,
                );
                match void.map_err(refused)? {
                    Some(void) => void,
                    None => return Ok(None),
                }
            }
            None => return Ok(None),
        };
        // `ifc-geometry` 0.34 describes a swept solid that a mapping scales
        // or mirrors with no `swept` (its profile parameters would not be the
        // authored ones) instead of refusing the body. Answering it would
        // state `Kind = extrusion` with no profile or placement, so the body
        // stays refused, as the description refused it before.
        if let Some(item) = body
            .items
            .iter()
            .find(|item| item.kind.is_swept_area() && item.swept.is_none())
        {
            return Err(PropertyResolutionError::Unavailable(message!(
                "the body cannot be described: {item} ({type_name}) is a swept solid that a mapping scales or mirrors, so its profile parameters would not be the authored ones",
                item = item.item,
                type_name = item.type_name
            )));
        }
        Ok(Some(body))
    }

    /// Whether `object`, which has no `Body`, is an opening whose one
    /// `Reference` representation is its void, as a Reference View authors
    /// it (#473). Any other product's `Reference` stands beside a body, and
    /// of several none is the whole void, so neither is described as one.
    fn references_its_void(&self, model: &Model, object: EntityId, type_name: &str) -> bool {
        self.release.schema.is_a(type_name, "IFCOPENINGELEMENT")
            && references(model, object) == Some(1)
    }

    /// Whether `id` is an element: a wall, a slab, a layer of either. A
    /// storey is made of its spaces, but is no body made of theirs.
    fn is_element(&self, model: &Model, id: EntityId) -> bool {
        model
            .get(id)
            .is_some_and(|entity| self.release.schema.is_a(&entity.type_name, "IFCELEMENT"))
    }

    fn read_parts(
        &self,
        model: &Model,
        object: EntityId,
    ) -> Result<Option<Facts>, PropertyResolutionError> {
        let units = self.units(model)?;
        if !self.is_element(model, object) || self.describe(model, object, &units)?.is_some() {
            return Ok(None);
        }
        let parts = self
            .parts
            .get_or_init(|| {
                let index = build_index(self.release, model, "IfcRelAggregates")
                    .map_err(|error| error.to_string())?;
                match index.absent.first() {
                    None => Ok(index),
                    Some(absent) => Err(message!("{type_name} {instance} has no `{attribute}`, so an element's parts are not known", type_name = absent.type_name, instance = absent.instance, attribute = absent.attribute)),
                }
            })
            .as_ref()
            .map_err(|message| PropertyResolutionError::Incomplete(message.clone()))?;
        let members = |whole: EntityId| parts.forward.get(&whole).map(Vec::as_slice);
        let Some(stated) = members(object) else {
            return Ok(None);
        };
        let mut facts = BTreeMap::new();
        let mut count = 0;
        // Depth first, in the file's order; an element is met once.
        let mut seen = BTreeSet::from([object]);
        let mut open: Vec<EntityId> = stated.iter().rev().map(|(part, _)| *part).collect();
        while let Some(part) = open.pop() {
            if !seen.insert(part) {
                return Err(PropertyResolutionError::Conflicting(message!(
                    "{part} is a part of {object} more than once",
                    part,
                    object
                )));
            }
            let body = self
                .describe(model, part, &units)
                .map_err(|error| naming(part, error))?;
            if let Some(body) = body {
                let detail = format!("body:{object}:part:{part}:{}", body.representation);
                let mut root = Writer {
                    model,
                    facts: &mut facts,
                    units: &units,
                    prefix: "Parts.".into(),
                    detail,
                };
                for item in &body.items {
                    count += 1;
                    write_item(&mut root.numbered(count, item), item);
                }
            } else if let Some(stated) = members(part) {
                open.extend(stated.iter().rev().map(|(part, _)| *part));
            } else {
                return Err(PropertyResolutionError::Incomplete(message!(
                    "part {part} of {object} states neither a body nor parts, so the body they make up is not known whole",
                    part,
                    object
                )));
            }
        }
        Writer {
            model,
            facts: &mut facts,
            units: &units,
            prefix: "Parts.".into(),
            detail: format!("body:{object}:parts"),
        }
        .integer("Count", count);
        Ok(Some(Facts {
            facts,
            // `Parts.Kind` names no one item of several, and none is ever
            // answered without its number.
            items: 0,
        }))
    }
}

/// `error` as a refusal of the whole `part` belongs to.
fn naming(part: EntityId, error: PropertyResolutionError) -> PropertyResolutionError {
    let named = |message: String| message!("part {part}: {message}", part, message);
    match error {
        PropertyResolutionError::Unavailable(message) => {
            PropertyResolutionError::Unavailable(named(message))
        }
        PropertyResolutionError::Incomplete(message) => {
            PropertyResolutionError::Incomplete(named(message))
        }
        PropertyResolutionError::Conflicting(message) => {
            PropertyResolutionError::Conflicting(named(message))
        }
        other => other,
    }
}

/// `IfcProduct.Representation`.
const PRODUCT_REPRESENTATION: usize = 6;

/// The number of `product`'s representations identified `Reference`.
fn references(model: &Model, product: EntityId) -> Option<usize> {
    let shape = Slots::new(product, model.get(product)?).opt_ref(PRODUCT_REPRESENTATION)?;
    let representations = ProductShape::new(shape, model.get(shape)?)
        .representations()
        .ok()?;
    Some(
        representations
            .into_iter()
            .filter(|id| {
                model.get(*id).is_some_and(|entity| {
                    Representation::new(*id, entity).identifier().as_deref()
                        == RepresentationPurpose::Reference.identifier()
                })
            })
            .count(),
    )
}

/// The project length unit, which must resolve, and the plane-angle unit,
/// which refuses only the angles when it does not.
fn units(model: &Model) -> Result<Units, String> {
    let scale = |measure: &str| match exact_unit(model, measure, None) {
        Ok(unit) if unit.offset == 0.0 && unit.scale.is_finite() && unit.scale > 0.0 => {
            Ok(unit.scale)
        }
        Ok(_) => Err(message!(
            "the project {measure} unit has no positive finite scale",
            measure
        )),
        Err(error) => Err(message!(
            "the project {measure} unit cannot be resolved exactly: {error}",
            measure,
            error = error.worded()
        )),
    };
    let length = scale("IFCLENGTHMEASURE")?;
    let (angle_scale, angle) = match scale("IFCPLANEANGLEMEASURE") {
        Ok(value) => (Some(value), None),
        // No factor refuses every angle read under it, each alone.
        Err(message) => (None, Some(message)),
    };
    Ok(Units {
        scale: UnitScale {
            length_to_metres: length,
            angle_to_radians: angle_scale,
        },
        angle,
    })
}

/// `angle` is the adapter's own reason for an angle unit it cannot resolve,
/// reported in place of the geometry crate's "declares no angle unit".
fn geometry_error(error: GeometryError, angle: Option<&str>) -> PropertyResolutionError {
    match error {
        GeometryError::AngleUnitUndeclared { .. } if angle.is_some() => {
            PropertyResolutionError::Incomplete(message!(
                "the body cannot be described: {angle}",
                angle = angle.unwrap_or_default()
            ))
        }
        GeometryError::Unsupported { .. } => PropertyResolutionError::Unavailable(message!(
            "the body cannot be described: {error}",
            error = error.worded()
        )),
        other => PropertyResolutionError::Incomplete(message!(
            "the body cannot be described: {other}",
            other
        )),
    }
}

/// The neutral name of an item kind; `None` for a kind this adapter does not
/// know yet, which refuses the item.
fn kind_name(kind: BodyKind) -> Option<&'static str> {
    Some(match kind {
        BodyKind::Extrusion => "extrusion",
        BodyKind::TaperedExtrusion => "tapered-extrusion",
        BodyKind::Revolution => "revolution",
        BodyKind::TaperedRevolution => "tapered-revolution",
        BodyKind::DirectrixSweep => "directrix-sweep",
        BodyKind::SweptDisk => "swept-disk",
        BodyKind::SectionedSpine => "sectioned-spine",
        BodyKind::Brep => "brep",
        BodyKind::Csg => "csg",
        BodyKind::CsgPrimitive => "csg-primitive",
        BodyKind::HalfSpace => "half-space",
        BodyKind::BoundingBox => "bounding-box",
        BodyKind::Tessellated => "tessellation",
        BodyKind::SurfaceModel => "surface-model",
        BodyKind::Face => "face",
        BodyKind::GeometricSet => "geometric-set",
        BodyKind::Curve => "curve",
        BodyKind::Surface => "surface",
        BodyKind::Point => "point",
        _ => return None,
    })
}

/// Collects facts under one prefix and locator.
struct Writer<'a> {
    model: &'a Model,
    facts: &'a mut BTreeMap<String, Fact>,
    units: &'a Units,
    prefix: String,
    detail: String,
}

impl Writer<'_> {
    fn nested(&mut self, prefix: &str, detail: String) -> Writer<'_> {
        Writer {
            model: self.model,
            facts: self.facts,
            units: self.units,
            prefix: format!("{}{prefix}", self.prefix),
            detail,
        }
    }

    /// The facts of the item numbered `number`, from 1.
    fn numbered(&mut self, number: usize, item: &BodyItem) -> Writer<'_> {
        let via = item
            .mapped_by
            .iter()
            .fold(String::new(), |via, mapped| format!("{via}{mapped}>"));
        let detail = format!("{}:{via}{}", self.detail, item.item);
        self.nested(&format!("Item{number}."), detail)
    }

    fn put(&mut self, name: &str, fact: Result<PropertyValue, PropertyResolutionError>) {
        let key = format!("{}{name}", self.prefix).to_ascii_lowercase();
        let detail = self.detail.clone();
        self.facts.insert(key, fact.map(|value| (value, detail)));
    }

    fn text(&mut self, name: &str, value: &str) {
        self.put(name, Ok(PropertyValue::String(value.to_owned())));
    }

    fn integer(&mut self, name: &str, value: usize) {
        self.put(
            name,
            i64::try_from(value)
                .map(PropertyValue::Integer)
                .map_err(|_| PropertyResolutionError::InvalidValue),
        );
    }

    fn decimal(&mut self, name: &str, value: f64) {
        self.put(
            name,
            if value.is_finite() {
                Ok(PropertyValue::Decimal(value))
            } else {
                Err(PropertyResolutionError::InvalidValue)
            },
        );
    }

    fn length(&mut self, name: &str, value: f64) {
        self.put(name, quantity(value, QuantityDimension::Length));
    }

    fn angle(&mut self, name: &str, value: f64) {
        let fact = match &self.units.angle {
            Some(reason) => Err(PropertyResolutionError::Incomplete(reason.clone())),
            None => quantity(value, QuantityDimension::PlaneAngle),
        };
        self.put(name, fact);
    }

    fn optional_length(&mut self, name: &str, value: Option<f64>) {
        if let Some(value) = value {
            self.length(name, value);
        }
    }

    fn optional_angle(&mut self, name: &str, value: Option<f64>) {
        if let Some(value) = value {
            self.angle(name, value);
        }
    }

    fn vector(&mut self, name: &str, value: [f64; 3]) {
        for (axis, component) in ["X", "Y", "Z"].iter().zip(value) {
            self.decimal(&format!("{name}{axis}"), component);
        }
    }

    fn point(&mut self, name: &str, value: [f64; 3]) {
        for (axis, component) in ["X", "Y", "Z"].iter().zip(value) {
            self.length(&format!("{name}{axis}"), component);
        }
    }
}

fn quantity(
    value: f64,
    dimension: QuantityDimension,
) -> Result<PropertyValue, PropertyResolutionError> {
    if value.is_finite() {
        Ok(PropertyValue::Quantity { value, dimension })
    } else {
        Err(PropertyResolutionError::InvalidValue)
    }
}

impl Facts {
    fn of(model: &Model, object: EntityId, body: &BodyDescription, units: &Units) -> Self {
        let mut facts = BTreeMap::new();
        let detail = format!("body:{object}:{}", body.representation);
        let mut root = Writer {
            model,
            facts: &mut facts,
            units,
            prefix: String::new(),
            detail: detail.clone(),
        };
        root.integer("Count", body.items.len());
        root.put(
            "Mapped",
            Ok(PropertyValue::Boolean(
                body.items.iter().any(|item| !item.mapped_by.is_empty()),
            )),
        );
        root.put("Mirrored", mirrored(body));
        let mut kinds: Vec<&str> = Vec::new();
        let mut unknown = None;
        for item in &body.items {
            match kind_name(item.kind) {
                Some(kind) => kinds.push(kind),
                None => unknown = Some(item.type_name.clone()),
            }
        }
        if !body.items.is_empty() {
            let fact = if let Some(type_name) = unknown {
                Err(PropertyResolutionError::Unavailable(message!(
                    "{type_name} is an item kind this adapter does not name yet",
                    type_name
                )))
            } else {
                kinds.sort_unstable();
                kinds.dedup();
                Ok(PropertyValue::List(
                    kinds
                        .into_iter()
                        .map(|kind| PropertyValue::String(kind.to_owned()))
                        .collect(),
                ))
            };
            root.put("Kinds", fact);
        }
        for (index, item) in body.items.iter().enumerate() {
            write_item(&mut root.numbered(index + 1, item), item);
            if body.items.len() == 1 {
                let detail = root.numbered(1, item).detail;
                write_item(&mut root.nested("", detail), item);
            }
        }
        Self {
            facts,
            items: body.items.len(),
        }
    }
}

fn write_item(writer: &mut Writer<'_>, item: &BodyItem) {
    match kind_name(item.kind) {
        Some(kind) => writer.text("Kind", kind),
        None => writer.put(
            "Kind",
            Err(PropertyResolutionError::Unavailable(message!(
                "{type_name} is an item kind this adapter does not name yet",
                type_name = item.type_name
            ))),
        ),
    }
    writer.put(
        "Mapped",
        Ok(PropertyValue::Boolean(!item.mapped_by.is_empty())),
    );
    if let Some(swept) = &item.swept {
        write_swept(writer, swept);
    }
    if let Some(disk) = &item.swept_disk {
        write_disk(writer, item, disk);
    }
}

/// The section of a body swept from a disk: a circle, or a ring where it
/// states an inner radius. A mapping that scales the item scales its radius,
/// so the authored one would not be the body's.
fn write_disk(writer: &mut Writer<'_>, item: &BodyItem, disk: &SweptDisk) {
    let detail = format!("{}:disk:{}", writer.detail, item.item);
    let mut profile = writer.nested("Profile.", detail);
    if !keeps_lengths(&item.item_world) {
        profile.put(
            "Type",
            Err(PropertyResolutionError::Unavailable(message!(
                "{item} ({type_name}) is swept from a disk that a mapping scales, so its radius would not be the authored one",
                item = item.item,
                type_name = item.type_name
            ))),
        );
        return;
    }
    profile.length("Radius", disk.radius);
    if let Some(inner) = disk.inner_radius {
        profile.length("WallThickness", disk.radius - inner);
        profile.text("Type", "circle-hollow");
    } else {
        profile.text("Type", "circle");
    }
}

/// Whether `frame` keeps every length: its axes are square to one another
/// and one long, mirrored or not.
fn keeps_lengths(frame: &Transform) -> bool {
    let dot = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let [x, y, z] = frame.basis;
    [x, y, z]
        .iter()
        .all(|axis| (dot(*axis, *axis) - 1.0).abs() <= 1e-9)
        && [(x, y), (y, z), (z, x)]
            .iter()
            .all(|(a, b)| dot(*a, *b).abs() <= 1e-9)
}

fn write_swept(writer: &mut Writer<'_>, swept: &SweptSolid) {
    let detail = writer.detail.clone();
    write_profile(
        &mut writer.nested(
            "Profile.",
            format!("{detail}:profile:{}", swept.profile.entity),
        ),
        &swept.profile,
    );
    if let Some(end) = &swept.end_profile {
        write_profile(
            &mut writer.nested("EndProfile.", format!("{detail}:profile:{}", end.entity)),
            end,
        );
    }
    write_placement(writer, &swept.placement_world);
    match &swept.path {
        SweepPath::Extrusion {
            direction_world,
            depth,
            ..
        } => {
            writer.length("Extrusion.Depth", *depth);
            writer.vector("Extrusion.Direction", *direction_world);
            // The angle between the extrusion's line (either sense) and the
            // vertical: 0 for a wall extruded up or down, π/2 for a beam.
            let inclination = direction_world[2].abs().min(1.0).acos();
            writer.put(
                "Extrusion.Inclination",
                quantity(inclination, QuantityDimension::PlaneAngle),
            );
        }
        SweepPath::Revolution {
            axis_origin_world,
            axis_direction_world,
            angle,
            ..
        } => {
            writer.angle("Revolution.Angle", *angle);
            writer.point("Revolution.Origin", *axis_origin_world);
            writer.vector("Revolution.Axis", *axis_direction_world);
        }
        // A directrix is a curve; the body states no scalar path facts for it.
        _ => {}
    }
}

/// Whether the transform placing the body reverses its orientation.
///
/// Each item's frame (`BodyItem::item_world`) composes the context, the
/// product placement and every mapping it was reached through, so a mapping
/// that mirrors any item kind shows as a negative determinant. Placements are
/// right-handed by construction, so a body without a mirroring mapping is not
/// mirrored. A degenerate frame, or items mirrored and not, leave the body's
/// handedness undecided, never guessed.
fn mirrored(body: &BodyDescription) -> Result<PropertyValue, PropertyResolutionError> {
    let mut answer = None;
    for item in &body.items {
        let Some(mirrored) = item.is_mirrored() else {
            return Err(PropertyResolutionError::Unavailable(message!(
                "the frame of item {item} is degenerate, so whether it mirrors the body cannot be read",
                item = item.item
            )));
        };
        match answer {
            Some(earlier) if earlier != mirrored => {
                return Err(PropertyResolutionError::Conflicting(
                    "some items of the body are mirrored and others are not".into(),
                ));
            }
            _ => answer = Some(mirrored),
        }
    }
    Ok(PropertyValue::Boolean(answer.unwrap_or(false)))
}

fn write_placement(writer: &mut Writer<'_>, placement: &Transform) {
    writer.point("Placement.Origin", placement.origin);
    let [x, y, z] = placement.basis;
    writer.vector("Placement.XAxis", x);
    writer.vector("Placement.YAxis", y);
    writer.vector("Placement.ZAxis", z);
}

/// The neutral family name and the family's parameters.
#[allow(clippy::too_many_lines)]
fn write_profile(writer: &mut Writer<'_>, profile: &ProfileDescription) {
    if let Some(name) = &profile.name {
        writer.text("Name", name);
    }
    if let Some(position) = &profile.position {
        writer.length("PositionX", position.origin[0]);
        writer.length("PositionY", position.origin[1]);
        // Dimensionless axes: the angle needs no unit.
        writer.put(
            "PositionAngle",
            quantity(
                position.x_axis[1].atan2(position.x_axis[0]),
                QuantityDimension::PlaneAngle,
            ),
        );
    }
    let family = match &profile.parameters {
        ProfileParameters::Rectangle { x_dim, y_dim, .. } => {
            writer.length("XDim", *x_dim);
            writer.length("YDim", *y_dim);
            "rectangle"
        }
        ProfileParameters::RoundedRectangle {
            x_dim,
            y_dim,
            rounding_radius,
            ..
        } => {
            writer.length("XDim", *x_dim);
            writer.length("YDim", *y_dim);
            writer.length("RoundingRadius", *rounding_radius);
            "rounded-rectangle"
        }
        ProfileParameters::RectangleHollow {
            x_dim,
            y_dim,
            wall_thickness,
            inner_fillet_radius,
            outer_fillet_radius,
            ..
        } => {
            writer.length("XDim", *x_dim);
            writer.length("YDim", *y_dim);
            writer.length("WallThickness", *wall_thickness);
            writer.optional_length("InnerFilletRadius", *inner_fillet_radius);
            writer.optional_length("OuterFilletRadius", *outer_fillet_radius);
            "rectangle-hollow"
        }
        ProfileParameters::Circle { radius, .. } => {
            writer.length("Radius", *radius);
            "circle"
        }
        ProfileParameters::CircleHollow {
            radius,
            wall_thickness,
            ..
        } => {
            writer.length("Radius", *radius);
            writer.length("WallThickness", *wall_thickness);
            "circle-hollow"
        }
        ProfileParameters::Ellipse {
            semi_axis_1,
            semi_axis_2,
            ..
        } => {
            writer.length("SemiAxis1", *semi_axis_1);
            writer.length("SemiAxis2", *semi_axis_2);
            "ellipse"
        }
        ProfileParameters::IShape {
            overall_width,
            overall_depth,
            web_thickness,
            flange_thickness,
            fillet_radius,
            flange_edge_radius,
            flange_slope,
            ..
        } => {
            writer.length("OverallWidth", *overall_width);
            writer.length("OverallDepth", *overall_depth);
            writer.length("WebThickness", *web_thickness);
            writer.length("FlangeThickness", *flange_thickness);
            writer.optional_length("FilletRadius", *fillet_radius);
            writer.optional_length("FlangeEdgeRadius", *flange_edge_radius);
            writer.optional_angle("FlangeSlope", *flange_slope);
            "i-shape"
        }
        ProfileParameters::AsymmetricIShape {
            bottom_flange_width,
            overall_depth,
            web_thickness,
            bottom_flange_thickness,
            bottom_flange_fillet_radius,
            top_flange_width,
            top_flange_thickness,
            top_flange_fillet_radius,
            bottom_flange_edge_radius,
            bottom_flange_slope,
            top_flange_edge_radius,
            top_flange_slope,
            ..
        } => {
            writer.length("BottomFlangeWidth", *bottom_flange_width);
            writer.length("OverallDepth", *overall_depth);
            writer.length("WebThickness", *web_thickness);
            writer.length("BottomFlangeThickness", *bottom_flange_thickness);
            writer.optional_length("BottomFlangeFilletRadius", *bottom_flange_fillet_radius);
            writer.length("TopFlangeWidth", *top_flange_width);
            writer.optional_length("TopFlangeThickness", *top_flange_thickness);
            writer.optional_length("TopFlangeFilletRadius", *top_flange_fillet_radius);
            writer.optional_length("BottomFlangeEdgeRadius", *bottom_flange_edge_radius);
            writer.optional_angle("BottomFlangeSlope", *bottom_flange_slope);
            writer.optional_length("TopFlangeEdgeRadius", *top_flange_edge_radius);
            writer.optional_angle("TopFlangeSlope", *top_flange_slope);
            "asymmetric-i-shape"
        }
        ProfileParameters::LShape {
            depth,
            width,
            thickness,
            fillet_radius,
            edge_radius,
            leg_slope,
            ..
        } => {
            writer.length("Depth", *depth);
            writer.optional_length("Width", *width);
            writer.length("Thickness", *thickness);
            writer.optional_length("FilletRadius", *fillet_radius);
            writer.optional_length("EdgeRadius", *edge_radius);
            writer.optional_angle("LegSlope", *leg_slope);
            "l-shape"
        }
        ProfileParameters::TShape {
            depth,
            flange_width,
            web_thickness,
            flange_thickness,
            fillet_radius,
            flange_edge_radius,
            web_edge_radius,
            web_slope,
            flange_slope,
            ..
        } => {
            writer.length("Depth", *depth);
            writer.length("FlangeWidth", *flange_width);
            writer.length("WebThickness", *web_thickness);
            writer.length("FlangeThickness", *flange_thickness);
            writer.optional_length("FilletRadius", *fillet_radius);
            writer.optional_length("FlangeEdgeRadius", *flange_edge_radius);
            writer.optional_length("WebEdgeRadius", *web_edge_radius);
            writer.optional_angle("WebSlope", *web_slope);
            writer.optional_angle("FlangeSlope", *flange_slope);
            "t-shape"
        }
        ProfileParameters::UShape {
            depth,
            flange_width,
            web_thickness,
            flange_thickness,
            fillet_radius,
            edge_radius,
            flange_slope,
            ..
        } => {
            writer.length("Depth", *depth);
            writer.length("FlangeWidth", *flange_width);
            writer.length("WebThickness", *web_thickness);
            writer.length("FlangeThickness", *flange_thickness);
            writer.optional_length("FilletRadius", *fillet_radius);
            writer.optional_length("EdgeRadius", *edge_radius);
            writer.optional_angle("FlangeSlope", *flange_slope);
            "u-shape"
        }
        ProfileParameters::CShape {
            depth,
            width,
            wall_thickness,
            girth,
            internal_fillet_radius,
            ..
        } => {
            writer.length("Depth", *depth);
            writer.length("Width", *width);
            writer.length("WallThickness", *wall_thickness);
            writer.length("Girth", *girth);
            writer.optional_length("InternalFilletRadius", *internal_fillet_radius);
            "c-shape"
        }
        ProfileParameters::ZShape {
            depth,
            flange_width,
            web_thickness,
            flange_thickness,
            fillet_radius,
            edge_radius,
            ..
        } => {
            writer.length("Depth", *depth);
            writer.length("FlangeWidth", *flange_width);
            writer.length("WebThickness", *web_thickness);
            writer.length("FlangeThickness", *flange_thickness);
            writer.optional_length("FilletRadius", *fillet_radius);
            writer.optional_length("EdgeRadius", *edge_radius);
            "z-shape"
        }
        ProfileParameters::Trapezium {
            bottom_x_dim,
            top_x_dim,
            y_dim,
            top_x_offset,
            ..
        } => {
            writer.length("BottomXDim", *bottom_x_dim);
            writer.length("TopXDim", *top_x_dim);
            writer.length("YDim", *y_dim);
            writer.length("TopXOffset", *top_x_offset);
            "trapezium"
        }
        ProfileParameters::ArbitraryClosed { .. } => {
            write_outline(writer, profile.entity, 0);
            "arbitrary-closed"
        }
        ProfileParameters::ArbitraryWithVoids { inner_curves, .. } => {
            writer.integer("VoidCount", inner_curves.len());
            write_outline(writer, profile.entity, inner_curves.len());
            "arbitrary-with-voids"
        }
        // A swept area never has an open profile: the description refuses it.
        ProfileParameters::ArbitraryOpen { .. } => "arbitrary-open",
        ProfileParameters::CenterLine { thickness, .. } => {
            writer.length("Thickness", *thickness);
            "center-line"
        }
        ProfileParameters::Composite {
            profiles, label, ..
        } => {
            writer.integer("Count", profiles.len());
            if let Some(label) = label {
                writer.text("Label", label);
            }
            for (index, member) in profiles.iter().enumerate() {
                let detail = format!("{}>{}", writer.detail, member.entity);
                write_profile(
                    &mut writer.nested(&format!("Member{}.", index + 1), detail),
                    member,
                );
            }
            "composite"
        }
        ProfileParameters::Derived { parent, label, .. } => {
            if let Some(label) = label {
                writer.text("Label", label);
            }
            let detail = format!("{}>{}", writer.detail, parent.entity);
            write_profile(&mut writer.nested("Parent.", detail), parent);
            "derived"
        }
        ProfileParameters::Mirrored { parent, label, .. } => {
            if let Some(label) = label {
                writer.text("Label", label);
            }
            let detail = format!("{}>{}", writer.detail, parent.entity);
            write_profile(&mut writer.nested("Parent.", detail), parent);
            "mirrored"
        }
        _ => {
            writer.put(
                "Type",
                Err(PropertyResolutionError::Unavailable(message!(
                    "{type_name} is a profile family this adapter does not name yet",
                    type_name = profile.type_name
                ))),
            );
            return;
        }
    };
    writer.text("Type", family);
}

/// An arbitrary profile's outline as `OutlineX` and `OutlineY`, and each of
/// its `voids` as `Void<n>.OutlineX` and `Void<n>.OutlineY`: the vertices
/// of each ring in the order the file states them, the closing vertex not
/// repeated, in the profile's coordinates.
///
/// `ifc-geometry`'s `profile_outline` (openbimrs/ifc#166) reads them from
/// polylines and line-only indexed poly curves. A curved segment, or any
/// other curve family, cannot be stated as vertices: it refuses every
/// outline fact of the profile, never a chorded polygon, and leaves the
/// profile's other facts standing.
fn write_outline(writer: &mut Writer<'_>, profile: EntityId, voids: usize) {
    let mut names = vec![("OutlineX".to_owned(), "OutlineY".to_owned())];
    names.extend((1..=voids).map(|n| (format!("Void{n}.OutlineX"), format!("Void{n}.OutlineY"))));
    let outline = match profile_outline(writer.model, &writer.units.scale, profile) {
        Ok(outline) if outline.inner.len() == voids => outline,
        Ok(outline) => {
            let error = PropertyResolutionError::Conflicting(message!(
                "the outline of {profile} has {inner_count} voids, its description {voids}",
                profile,
                inner_count = outline.inner.len(),
                voids
            ));
            for (x, y) in names {
                writer.put(&x, Err(error.clone()));
                writer.put(&y, Err(error.clone()));
            }
            return;
        }
        Err(error) => {
            let error = match error {
                GeometryError::Unsupported { .. } => {
                    PropertyResolutionError::Unavailable(message!(
                        "the outline cannot be stated as vertices: {error}",
                        error = error.worded()
                    ))
                }
                other => PropertyResolutionError::Incomplete(message!(
                    "the outline cannot be read: {other}",
                    other
                )),
            };
            for (x, y) in names {
                writer.put(&x, Err(error.clone()));
                writer.put(&y, Err(error.clone()));
            }
            return;
        }
    };
    let rings = std::iter::once(&outline.outer).chain(&outline.inner);
    for ((x, y), ring) in names.into_iter().zip(rings) {
        let coordinates = |axis: usize| {
            ring.iter()
                .map(|vertex| quantity(vertex[axis], QuantityDimension::Length))
                .collect::<Result<Vec<_>, _>>()
                .map(PropertyValue::List)
        };
        writer.put(&x, coordinates(0));
        writer.put(&y, coordinates(1));
    }
}
