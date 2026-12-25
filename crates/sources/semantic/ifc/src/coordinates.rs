//! The source coordinate system from IFC representation contexts.
//!
//! An IFC file states its coordinate system on its model context, the root
//! `IfcGeometricRepresentationContext` whose `ContextType` is `Model`:
//!
//! - `WorldCoordinateSystem` is the frame model coordinates are stated in. It
//!   is resolved by `ifc-geometry`'s `axis_placement_transform`, the same
//!   reader that places bodies, and its origin is converted through the exact
//!   project length unit, never assumed to be in metres.
//! - `TrueNorth` is the plan direction of geographic north.
//! - A coordinate operation whose `SourceCRS` is that context maps the
//!   model onto the named `TargetCRS`: an IFC4/IFC4X3 `IfcMapConversion`, an
//!   IFC4X3 `IfcMapConversionScaled` or an IFC4X3 `IfcRigidOperation` with
//!   length coordinates, each resolved by `ifc-georef` (built without its
//!   `transform` feature, so without a geometry kernel). Unset
//!   `XAxisAbscissa`/`XAxisOrdinate`/`Scale` take the schema defaults; a
//!   rigid operation is a translation (no rotation, scale 1); a scaled
//!   conversion's factors fold into the scale when they are equal and are
//!   refused by name when they are not, since a map conversion holds one
//!   scale. The offset is in the target's `MapUnit`; an unstated one is the
//!   project length unit, as IFC prescribes, and the conversion and its
//!   evidence say so (`map-unit-project-default`). Whatever `ifc-georef`
//!   refuses (a dangling, mistyped or shared `SourceCRS`, an unresolvable
//!   unit) refuses the coordinate system with its reason.
//! - The site placement is the `ObjectPlacement` of the file's one `IfcSite`,
//!   composed by `ifc-geometry`'s `PlacementResolver` as object frames are,
//!   origin in metres through the exact project length unit. No site is
//!   absent; several sites, a grid placement or a placement that cannot be
//!   resolved exactly leave it unknown, with the reason.
//!
//! A file without a model context states no coordinate system. Several root
//! model contexts state one coordinate system when each, read on its own,
//! states the same: world frames equal as resolved (the same placement, or
//! placements stating the same numbers), the same true north and the same
//! map conversion or none. The comparison is exact, not within the
//! contexts' `Precision`: frames that differ at all leave open which one the
//! geometry is stated in, and choosing one would be a guess. Contexts that
//! differ in anything else are ambiguous and refused, naming what differs,
//! and so are several conversions of one context. `Precision` places
//! nothing, so contexts may differ in it. IFC2X3 has no map conversion, so
//! its files state none.

use crate::library::Worded as _;
use axioval_ir::wording::Listed as _;
use std::sync::Arc;

use axioval_engine::{
    CoordinateFrame, CoordinateSystemError, CoordinateSystemService, MapConversion,
    MetricDirection, SitePlacement, SourceCoordinateSystem, SourceSnapshot,
};
use axioval_ir::{Evidence, SourceId};
use ifc_geometry::constraint::local::PlacementResolver;
use ifc_geometry::resource::{Direction, axis_placement_transform};
use ifc_geometry::{RepresentationContext, all_contexts};
use ifc_georef::{
    GeorefError, GeorefView, OperationKind, resolve_operation_source, resolve_project_to_map_in,
};
use ifc_model::{Entity, EntityId, Model, Value};
use ifc_properties::exact_unit;

use crate::release::Release;

pub(crate) struct IfcCoordinateSystem {
    release: Release,
    model: Arc<Model>,
    snapshots: Arc<[SourceSnapshot]>,
}

impl IfcCoordinateSystem {
    pub(crate) fn new(
        release: Release,
        model: Arc<Model>,
        snapshots: Arc<[SourceSnapshot]>,
    ) -> Self {
        Self {
            release,
            model,
            snapshots,
        }
    }

    /// The value of `entity`'s attribute `name`, by its slot in this
    /// release's schema.
    fn attribute<'m>(&self, entity: &'m Entity, name: &str) -> Option<&'m Value> {
        let slot = self
            .release
            .schema
            .attribute_names(&entity.type_name)
            .iter()
            .position(|attribute| attribute.eq_ignore_ascii_case(name))?;
        entity.attribute(slot)
    }

    fn reference(&self, entity: &Entity, name: &str) -> Option<EntityId> {
        match self.attribute(entity, name) {
            Some(Value::Ref(id)) => Some(*id),
            _ => None,
        }
    }

    /// The root model contexts, in id order.
    fn model_contexts(&self) -> Vec<RepresentationContext<'_>> {
        let mut contexts: Vec<RepresentationContext<'_>> = all_contexts(&self.model)
            .into_iter()
            .filter(|context| {
                !context.is_sub_context()
                    && context
                        .context_type()
                        .is_some_and(|kind| kind.eq_ignore_ascii_case("Model"))
            })
            .collect();
        contexts.sort_by_key(RepresentationContext::id);
        contexts
    }

    /// The one frame the root model `contexts` state (at least one): each
    /// context's world frame, true north and coordinate operation, read on
    /// its own. Several contexts state one frame only when every statement
    /// is equal as resolved, exactly; any difference is ambiguous, naming
    /// what differs, since nothing says which context applies.
    fn statement(
        &self,
        contexts: &[RepresentationContext<'_>],
    ) -> Result<Statement, CoordinateSystemError> {
        let ids: Vec<EntityId> = contexts.iter().map(RepresentationContext::id).collect();
        let maps = self.maps(&ids)?;
        let mut statements = Vec::with_capacity(contexts.len());
        for (context, map) in contexts.iter().zip(maps) {
            statements.push(Statement {
                contexts: vec![context.id()],
                world: self.world(context)?,
                true_north: self.true_north(context)?,
                maps: map.iter().map(|(id, _)| *id).collect(),
                map: map.map(|(_, map)| map),
            });
        }
        let mut statements = statements.into_iter();
        let mut one = statements
            .next()
            .ok_or_else(|| CoordinateSystemError::Unreadable("no model context".into()))?;
        let mut differing = Vec::new();
        for other in statements {
            if other.world != one.world {
                differing.push("world coordinate systems");
            }
            #[allow(clippy::float_cmp)] // Equal as stated, not measured.
            let same_north = other.true_north == one.true_north;
            if !same_north {
                differing.push("true norths");
            }
            if other.map != one.map {
                differing.push("map conversions");
            }
            one.contexts.extend(other.contexts);
            one.maps.extend(other.maps);
        }
        if !differing.is_empty() {
            differing.sort_unstable();
            differing.dedup();
            return Err(CoordinateSystemError::Ambiguous(message!(
                "{contexts} model contexts ({contexts_2}) state different {differing}",
                contexts = one.contexts.len(),
                contexts_2 = joined(&one.contexts, ", "),
                differing = differing.listed(", ")
            )));
        }
        one.maps.sort_unstable();
        one.maps.dedup();
        Ok(one)
    }

    fn world(
        &self,
        context: &RepresentationContext<'_>,
    ) -> Result<CoordinateFrame, CoordinateSystemError> {
        let id = context
            .world_coordinate_system(&self.model)
            .ok_or_else(|| {
                CoordinateSystemError::Unreadable(message!(
                    "{context}.WorldCoordinateSystem is not set",
                    context = context.id()
                ))
            })?;
        let entity = self
            .model
            .get(id)
            .ok_or_else(|| CoordinateSystemError::Unreadable(message!("{id} is missing", id)))?;
        let transform = axis_placement_transform(&self.model, id, entity)
            .map_err(|error| CoordinateSystemError::Unsupported(error.worded()))?;
        frame(transform.origin, transform.basis, self.metres()?)
    }

    /// Metres per project length unit, resolved exactly.
    fn metres(&self) -> Result<f64, CoordinateSystemError> {
        match exact_unit(&self.model, "IFCLENGTHMEASURE", None) {
            Ok(unit) if unit.offset == 0.0 && unit.scale.is_finite() && unit.scale > 0.0 => {
                Ok(unit.scale)
            }
            Ok(_) => Err(CoordinateSystemError::Unreadable(
                "the project length unit has no positive finite scale".into(),
            )),
            Err(error) => Err(CoordinateSystemError::Unreadable(message!(
                "the project length unit cannot be resolved exactly: {error}",
                error = error.worded()
            ))),
        }
    }

    /// The placement of the file's one site, and the site's id.
    fn site(&self) -> (SitePlacement, Option<EntityId>) {
        let sites = self.model.ids_of_type("IFCSITE");
        let id = match sites {
            [] => return (SitePlacement::Absent, None),
            [id] => *id,
            several => {
                return (
                    SitePlacement::Unknown(message!(
                        "{several_count} sites ({several}); none of them is the source's site",
                        several_count = several.len(),
                        several = several
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .listed(", ")
                    )),
                    None,
                );
            }
        };
        match self.site_frame(id) {
            Ok(frame) => (SitePlacement::Stated(frame), Some(id)),
            Err(reason) => (SitePlacement::Unknown(reason), Some(id)),
        }
    }

    fn site_frame(&self, id: EntityId) -> Result<CoordinateFrame, String> {
        let entity = self
            .model
            .get(id)
            .ok_or_else(|| message!("{id} is missing", id))?;
        let placement = match self.attribute(entity, "ObjectPlacement") {
            Some(Value::Ref(placement)) => *placement,
            Some(Value::Null) | None => {
                return Err(message!("{id}.ObjectPlacement is not set", id));
            }
            Some(_) => return Err(message!("{id}.ObjectPlacement is not a reference", id)),
        };
        let kind = self
            .model
            .get(placement)
            .map(|entity| entity.type_name.to_ascii_uppercase())
            .ok_or_else(|| {
                message!("{id}.ObjectPlacement {placement} is missing", id, placement)
            })?;
        if kind != "IFCLOCALPLACEMENT" {
            return Err(message!(
                "{id} is placed by {kind} {placement}; only IfcLocalPlacement chains are resolved",
                id,
                kind,
                placement
            ));
        }
        let transform = PlacementResolver::new()
            .world_transform(&self.model, placement)
            .map_err(|error| error.worded())?;
        let metres = self.metres().map_err(|error| error.to_string())?;
        frame(transform.origin, transform.basis, metres)
            .map_err(|error| message!("{id}'s placement: {error}", id, error))
    }

    fn true_north(
        &self,
        context: &RepresentationContext<'_>,
    ) -> Result<Option<[f64; 2]>, CoordinateSystemError> {
        let Some(id) = context.true_north(&self.model) else {
            return Ok(None);
        };
        let entity = self
            .model
            .get(id)
            .ok_or_else(|| CoordinateSystemError::Unreadable(message!("{id} is missing", id)))?;
        let ratios = Direction::new(id, entity)
            .ratios()
            .map_err(|error| CoordinateSystemError::Unreadable(error.worded()))?;
        match ratios.as_slice() {
            [x, y] | [x, y, _] => Ok(Some([*x, *y])),
            _ => Err(CoordinateSystemError::Unreadable(message!(
                "{id} is not a plan direction",
                id
            ))),
        }
    }

    /// The coordinate operation of each of `contexts`, the root model
    /// contexts, if the file states one, resolved by `ifc-georef`.
    fn maps(
        &self,
        contexts: &[EntityId],
    ) -> Result<Vec<Option<(EntityId, MapConversion)>>, CoordinateSystemError> {
        let operations: Vec<EntityId> = OPERATIONS
            .iter()
            .flat_map(|kind| self.model.ids_of_type(kind).iter().copied())
            .collect();
        if operations.is_empty() {
            return Ok(vec![None; contexts.len()]);
        }
        let own = |context: EntityId| -> Vec<EntityId> {
            operations
                .iter()
                .copied()
                .filter(|&id| {
                    self.model
                        .get(id)
                        .and_then(|entity| self.reference(entity, "SourceCRS"))
                        == Some(context)
                })
                .collect()
        };
        let view = GeorefView::for_model(&self.model).map_err(|error| refused(&error))?;
        if contexts.iter().all(|&context| own(context).is_empty()) {
            // An operation whose source `ifc-georef` refuses (dangling, of
            // the wrong type, shared) makes the map unreadable; one from a
            // valid other source is not a model context's.
            for &operation in &operations {
                resolve_operation_source(&view, operation).map_err(|error| refused(&error))?;
            }
            return Err(CoordinateSystemError::Unsupported(message!(
                "coordinate operations {operations} convert from something other than the model context {contexts}",
                operations = joined(&operations, ", "),
                contexts = joined(contexts, ", ")
            )));
        }
        // A model context without an operation of its own, beside one with
        // it, states no map conversion: it differs from the other's.
        contexts
            .iter()
            .map(|&context| match own(context).as_slice() {
                [] => Ok(None),
                [id] => self.map(&view, *id).map(Some),
                several => Err(CoordinateSystemError::Ambiguous(message!(
                    "{several_count} map conversions of the model context {context}",
                    several_count = several.len(),
                    context
                ))),
            })
            .collect()
    }

    /// The coordinate operation `id` of a model context, resolved by
    /// `ifc-georef`.
    fn map(
        &self,
        view: &GeorefView<'_>,
        id: EntityId,
    ) -> Result<(EntityId, MapConversion), CoordinateSystemError> {
        let resolved =
            resolve_project_to_map_in(view, id, self.metres()?).map_err(|error| refused(&error))?;
        let scale = match resolved.kind {
            OperationKind::MapConversionScaled { factors: (x, y, z) } => {
                #[allow(clippy::float_cmp)] // Equal as stated, not measured.
                let uniform = x == y && y == z;
                if !uniform {
                    return Err(CoordinateSystemError::Unsupported(message!(
                        "IfcMapConversionScaled {id} scales its axes unequally (FactorX {x}, FactorY {y}, FactorZ {z}); a map conversion holds one scale",
                        id,
                        x,
                        y,
                        z
                    )));
                }
                resolved.declared_scale * x
            }
            _ => resolved.declared_scale,
        };
        let target = resolved
            .target_crs
            .name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .map(str::to_owned);
        let map = MapConversion::try_new(
            target,
            [
                resolved.eastings,
                resolved.northings,
                resolved.orthogonal_height,
            ],
            [resolved.x_axis_direction.0, resolved.x_axis_direction.1],
            scale,
            Some(resolved.map_unit.metres_per_unit),
        )?
        .with_height_reference(resolved.target_crs.vertical_datum.clone())
        .with_geodetic_datum(resolved.target_crs.geodetic_datum.clone())
        .with_source_unit(resolved.project_unit.metres_per_unit);
        Ok((
            id,
            if resolved.declared_map_unit().is_none() {
                map.with_map_unit_by_default()
            } else {
                map
            },
        ))
    }
}

/// The frame the root model contexts state as one.
struct Statement {
    /// The contexts stating it, in id order.
    contexts: Vec<EntityId>,
    world: CoordinateFrame,
    true_north: Option<[f64; 2]>,
    map: Option<MapConversion>,
    /// The coordinate operations stating `map`, in id order.
    maps: Vec<EntityId>,
}

/// `ids` as written, separated by `separator`.
fn joined(ids: &[EntityId], separator: &str) -> String {
    ids.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(separator)
}

/// The coordinate operations `ifc-georef` resolves onto a map: IFC4's
/// `IfcMapConversion`, and IFC4X3's scaled conversion and rigid operation.
const OPERATIONS: [&str; 3] = [
    "IFCMAPCONVERSION",
    "IFCMAPCONVERSIONSCALED",
    "IFCRIGIDOPERATION",
];

/// An `ifc-georef` refusal: a construct it does not lower is unsupported,
/// anything else unreadable, each with the library's reason.
fn refused(error: &GeorefError) -> CoordinateSystemError {
    match error {
        GeorefError::UnsupportedOperation { .. }
        | GeorefError::CoordinateMeasureMismatch { .. }
        | GeorefError::UnsupportedSchema { .. } => CoordinateSystemError::Unsupported(message!(
            "map conversion: {error}",
            error = error.worded()
        )),
        _ => CoordinateSystemError::Unreadable(message!(
            "map conversion: {error}",
            error = error.worded()
        )),
    }
}

/// A frame from a composed placement, its origin scaled to metres.
fn frame(
    origin: [f64; 3],
    basis: [[f64; 3]; 3],
    metres: f64,
) -> Result<CoordinateFrame, CoordinateSystemError> {
    let axis = |vector: [f64; 3]| {
        MetricDirection::try_new(vector).map_err(|_| CoordinateSystemError::InvalidMeasurement)
    };
    let [x, y, z] = basis;
    CoordinateFrame::try_new(
        origin.map(|value| value * metres),
        axis(x)?,
        axis(y)?,
        axis(z)?,
    )
}

impl CoordinateSystemService for IfcCoordinateSystem {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.snapshots
    }

    fn coordinate_system(
        &self,
        source: &SourceId,
    ) -> Result<SourceCoordinateSystem, CoordinateSystemError> {
        let fingerprint = self.snapshots[0].fingerprint();
        let (site, site_id) = self.site();
        let site_locator = site_id.map_or_else(String::new, |id| format!(":site:{id}"));
        let contexts = self.model_contexts();
        if contexts.is_empty() {
            return Ok(SourceCoordinateSystem::try_new(
                source.clone(),
                None,
                None,
                None,
                Evidence::exact(
                    source.clone(),
                    format!("ifc:{fingerprint}:coordinate-system:no-model-context{site_locator}"),
                ),
            )?
            .with_site(site));
        }
        let Statement {
            contexts,
            world,
            true_north,
            map,
            maps,
        } = self.statement(&contexts)?;
        // Several contexts stating one frame are all named, joined by `+`.
        let locator = format!(
            "ifc:{fingerprint}:coordinate-system:{}:{}{site_locator}",
            joined(&contexts, "+"),
            map.as_ref().map_or_else(
                || "no-map-conversion".to_owned(),
                // An unstated `MapUnit` is the project length unit, and the
                // evidence says so: never presented as stated.
                |map| if map.map_unit_by_default() {
                    format!("{}:map-unit-project-default", joined(&maps, "+"))
                } else {
                    joined(&maps, "+")
                }
            )
        );
        Ok(SourceCoordinateSystem::try_new(
            source.clone(),
            Some(world),
            true_north,
            map,
            Evidence::exact(source.clone(), locator),
        )?
        .with_site(site))
    }
}
