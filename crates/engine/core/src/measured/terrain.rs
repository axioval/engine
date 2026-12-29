//! Heights above the terrain as values: `above_terrain` (of an object's
//! placement origin, lowest or highest point, or level) and
//! `mean_terrain_height` (the mean terrain elevation along an outline), each
//! measured against the terrain the run was given ([`crate::terrain`]).
//!
//! The terrain is the ground the call names, `original` or `finished`;
//! one not supplied leaves the value not evaluated, never measured against
//! the other. The outline is the outer boundary of the object's footprint,
//! or of the union of the footprints of the `outline` kinds' objects
//! `outline_path` reaches (all of them in the object's source without a
//! path). A terrain in map coordinates is reached through the stated map
//! conversion of the object's source ([`MapPlacement`], shared with
//! context zones): `E = E0 + s (a x - b y)`, `N = N0 + s (b x + a y)`,
//! `H = z + H0`. Whatever [`MapPlacement::of`] refuses (no conversion, an
//! inexact map unit, a world frame not stated as the identity, a scale
//! that may convert units, another reference system than the terrain
//! names) leaves the value not evaluated.
//!
//! `elevation_above_datum` asks no terrain: it is the height of the same
//! point, extent or level on the map, `H = z + H0`. Whether a map's scale
//! stretches heights too is read either way, so a scale other than one makes
//! it the interval between `z` and `s z`. A source without a map conversion
//! has none.
//!
//! Every value is an interval: the terrain's, widened by its stated
//! accuracy, against the object's, rounded outward.

use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{ObjectId, QuantityDimension};

use super::{Answer, Measures};
use crate::coordinate_system::{CoordinateSystemServiceHandle, MapPlacement, MapPlacementRefusal};
use crate::local_origin::{LocalOrigin, LocalOrigins};
use crate::path::PathSegment;
use crate::properties::PropertyResolutionError;
use crate::terrain::{
    TerrainElevation, TerrainError, TerrainFrame, TerrainKind, TerrainOutlineRequest,
    TerrainPointRequest, TerrainServiceHandle, TerrainSurfaceStatement,
};

/// The height of a point, extent or level above the terrain.
pub(super) const ABOVE: &str = "above_terrain";
/// The mean terrain elevation along an outline.
pub(super) const MEAN: &str = "mean_terrain_height";

/// The elevation of a point, extent or level above the vertical datum its
/// source's map conversion states heights in.
pub(super) const DATUM: &str = "elevation_above_datum";

/// The names measured here.
pub(super) const NAMES: &[&str] = &[ABOVE, MEAN, DATUM];

/// How far, in metres, rounding a model point onto a map may move the
/// ground's elevation there: far above the error of the conversion's few
/// operations on coordinates of a few thousand kilometres, times any
/// gradient a terrain has.
const MAP_ROUNDING_METRES: f64 = 1e-6;

/// Refuses parameters that do not go together: `reference=beneath` is of a
/// point and `path` of a level.
pub(super) fn validate(call: &MeasuredCall) -> Result<(), String> {
    let name = call.name();
    let stated = |key: &str| call.argument(key).is_some();
    let of = call.choice("of");
    if name == DATUM {
        if let Some(MeasuredArgument::Text(datum)) = call.argument("datum")
            && crate::reference_system::height_system(datum).is_none()
        {
            return Err(message!(
                "`{name}` takes a known height system as `datum`, which `{datum}` is not",
                name,
                datum
            ));
        }
        if stated("path") && of != Some("level") {
            return Err(message!("`{name}` takes `path` only `of=level`", name));
        }
        return Ok(());
    }
    if name != ABOVE {
        return Ok(());
    }
    if call.choice("reference") == Some("beneath") {
        if of != Some("point") {
            return Err(message!(
                "`{name}` measures `reference=beneath` only `of=point`: beneath an extent or a level the terrain is no one height",
                name
            ));
        }
        if stated("outline") {
            return Err(message!(
                "`{name}` takes no `outline` with `reference=beneath`",
                name
            ));
        }
    }
    if stated("path") && of != Some("level") {
        return Err(message!("`{name}` takes `path` only `of=level`", name));
    }
    Ok(())
}

/// What a height is measured of.
struct Standing {
    /// Its elevation in the model's coordinates.
    range: (f64, f64),
    exact: bool,
    cited: String,
    /// Its plan position, where it is a point.
    point: Option<[f64; 2]>,
}

fn no_level(object: &ObjectId) -> Answer {
    Answer::Absent(message!("the path from {object} reaches no level", object))
}

/// Where a measured point lies in a terrain's coordinates: the source's
/// local frame (#372) back in its model coordinates, then on the terrain's.
#[derive(Clone, Copy, Debug)]
pub(super) struct Placement {
    /// The origin of the local frame the source is measured in.
    origin: LocalOrigin,
    /// The terrain's coordinates.
    frame: Frame,
}

/// A terrain's coordinates.
#[derive(Clone, Copy, Debug)]
enum Frame {
    /// The terrain is in the model's coordinates.
    Model,
    /// The terrain is on the map the source's conversion maps onto.
    Map(MapPlacement),
}

impl Placement {
    /// A measured plan point in the terrain's coordinates.
    pub(super) fn plan(self, point: [f64; 2]) -> [f64; 2] {
        let point = self.origin.to_model(point);
        match self.frame {
            Frame::Model => point,
            Frame::Map(map) => map.to_map(point),
        }
    }

    /// A model plan length in the terrain's coordinates.
    pub(super) fn length(self, metres: f64) -> f64 {
        match self.frame {
            Frame::Model => metres,
            Frame::Map(map) => metres * map.scale(),
        }
    }

    /// A measured height in the terrain's.
    pub(super) fn raised(self, metres: f64) -> f64 {
        match self.frame {
            Frame::Model => metres,
            Frame::Map(map) => metres + map.offset_metres()[2],
        }
    }

    /// A plan point of the terrain in the measured frame.
    pub(super) fn back(self, point: [f64; 2]) -> [f64; 2] {
        match self.frame {
            Frame::Model => point,
            Frame::Map(map) => map.to_model(point),
        }
    }

    /// How far moving a point into the terrain's coordinates may move the
    /// ground's height beneath it.
    pub(super) fn rounding(self) -> f64 {
        match self.frame {
            Frame::Model if self.origin.is_zero() => 0.0,
            _ => MAP_ROUNDING_METRES,
        }
    }

    /// A terrain elevation interval in the model's heights, rounded
    /// outward, widened by the placement's rounding: a point moved from
    /// the local frame or onto a map rounds, and the ground's elevation
    /// there with it.
    fn height(self, elevation: &TerrainElevation) -> Result<(f64, f64), PropertyResolutionError> {
        let measured = super::span(elevation.lower_metres(), elevation.upper_metres());
        let slack = super::span(-MAP_ROUNDING_METRES, MAP_ROUNDING_METRES);
        match self.frame {
            Frame::Model if self.origin.is_zero() => {
                Ok((elevation.lower_metres(), elevation.upper_metres()))
            }
            Frame::Model => super::bounds(measured.plus(slack)),
            Frame::Map(map) => {
                let offset = map.offset_metres()[2];
                super::bounds(
                    measured
                        .minus(super::span(offset, offset))
                        .and_then(|height| height.plus(slack)),
                )
            }
        }
    }
}

/// Where `object`'s coordinates lie in `surface`'s.
pub(super) fn placement_of(
    (origins, coordinates): (&LocalOrigins, Option<&CoordinateSystemServiceHandle>),
    name: &str,
    object: &ObjectId,
    surface: &TerrainSurfaceStatement,
) -> Result<Placement, PropertyResolutionError> {
    let origin = origins.of(&object.source);
    if surface.frame() == TerrainFrame::Model {
        return Ok(Placement {
            origin,
            frame: Frame::Model,
        });
    }
    let refused = |why: &str| {
        Measures::unavailable(
            name,
            object,
            &message!(
                "the {kind} terrain is in map coordinates, and {why}",
                kind = surface.kind(),
                why
            ),
        )
    };
    let system = coordinates
        .ok_or_else(|| Measures::missing(name, "coordinate-system"))?
        .coordinate_system(&object.source)
        .map_err(|error| refused(&message!("its source's coordinate system: {error}", error)))?;
    let placement = MapPlacement::of(&system, surface.crs()).map_err(|refusal| {
        Measures::unavailable(
            name,
            object,
            &match (&refusal, surface.crs()) {
                (MapPlacementRefusal::OtherTarget { .. }, Some(crs)) => {
                    message!(
                        "the {kind} terrain names `{crs}`, and {refusal}",
                        kind = surface.kind(),
                        crs,
                        refusal
                    )
                }
                _ => message!(
                    "the {kind} terrain is in map coordinates, and {refusal}",
                    kind = surface.kind(),
                    refusal
                ),
            },
        )
    })?;
    Ok(Placement {
        origin,
        frame: Frame::Map(placement),
    })
}

impl Measures {
    /// A height above the terrain, or the mean terrain height, of
    /// `object`, by `call`'s name.
    pub(super) fn terrain_measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = call.name();
        if name == DATUM {
            return self.elevation_above_datum(call, object);
        }
        let service = self
            .terrain
            .as_ref()
            .ok_or_else(|| Self::missing(name, "terrain"))?;
        let kind = call
            .choice("terrain")
            .and_then(TerrainKind::parse)
            .ok_or(PropertyResolutionError::InvalidRequest)?;
        let surface = service
            .surface(kind)
            .map_err(|error| Self::terrain_refused(name, object, &error))?;
        let placement = self.terrain_placement(name, object, &surface)?;
        let length = Some(QuantityDimension::Length);
        if name == MEAN {
            let (lower, upper, exact, locator) =
                self.mean_terrain(call, object, service, kind, placement)?;
            return Ok(Answer::Value(
                lower,
                upper,
                length,
                format!("{name}:{object};{locator}"),
                exact,
            ));
        }
        let Some(Standing {
            range: (low, high),
            exact,
            cited,
            point,
        }) = self.standing(call, object)?
        else {
            return Ok(no_level(object));
        };
        let (terrain, terrain_exact, locator) = if call.choice("reference") == Some("beneath") {
            let point = point.ok_or(PropertyResolutionError::InvalidRequest)?;
            let request = TerrainPointRequest::try_new(kind, placement.plan(point))
                .map_err(|error| Self::terrain_refused(name, object, &error))?;
            let elevation = service
                .measure_elevation(&request)
                .map_err(|error| Self::terrain_refused(name, object, &error))?;
            (
                placement.height(&elevation)?,
                elevation.is_exact(),
                elevation.locator().to_owned(),
            )
        } else {
            let (lower, upper, exact, locator) =
                self.mean_terrain(call, object, service, kind, placement)?;
            ((lower, upper), exact, locator)
        };
        let (lower, upper) =
            super::bounds(super::span(low, high).minus(super::span(terrain.0, terrain.1)))?;
        Ok(Answer::Value(
            lower,
            upper,
            length,
            format!("{name}:{object};{cited};{locator}"),
            exact && terrain_exact,
        ))
    }

    /// What a height is measured of: `call`'s `of` of `object`; `None` where
    /// its path reaches no level.
    fn standing(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<Option<Standing>, PropertyResolutionError> {
        let name = call.name();
        Ok(Some(match call.choice("of") {
            Some("point") => {
                let (origin, cited) = self.origin(name, object)?;
                Standing {
                    range: (origin[2], origin[2]),
                    exact: true,
                    cited,
                    point: Some([origin[0], origin[1]]),
                }
            }
            Some(end @ ("bottom" | "top")) => {
                let extent = self
                    .vertical
                    .as_ref()
                    .ok_or_else(|| Self::missing(name, "vertical-extent"))?
                    .measure_vertical_extent(object)
                    .map_err(|error| Self::unavailable(name, object, &error.to_string()))?;
                let bound = if end == "bottom" {
                    extent.bottom()
                } else {
                    extent.top()
                };
                Standing {
                    range: (bound.lower_metres(), bound.upper_metres()),
                    exact: extent.evidence().exact,
                    cited: extent.evidence().locator.clone(),
                    point: None,
                }
            }
            Some("level") => {
                let Some((level, elevation)) = self.level(call, object)? else {
                    return Ok(None);
                };
                Standing {
                    range: (elevation, elevation),
                    exact: true,
                    cited: format!("level:{level}"),
                    point: None,
                }
            }
            _ => return Err(PropertyResolutionError::InvalidRequest),
        }))
    }

    /// The elevation of what `call` names of `object` on the map of its
    /// source, above the height system the map conversion states or, with
    /// `datum`, the one named, refused where that is not surely it.
    fn elevation_above_datum(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = call.name();
        let refused = |why: String| Self::unavailable(name, object, &why);
        let system = self
            .coordinates
            .as_ref()
            .ok_or_else(|| Self::missing(name, "coordinate-system"))?
            .coordinate_system(&object.source)
            .map_err(|error| refused(error.to_string()))?;
        let Some(map) = system.map() else {
            return Ok(Answer::Absent(message!(
                "the source of {object} states no map conversion",
                object
            )));
        };
        if let Some(MeasuredArgument::Text(datum)) = call.argument("datum") {
            let asked = crate::reference_system::height_system(datum)
                .ok_or(PropertyResolutionError::InvalidRequest)?;
            let stated = map
                .heights()
                .map_err(|why| refused(message!("the model's map conversion {why}", why)))?;
            if stated != asked {
                return Err(refused(message!(
                    "the model's heights are in EPSG:{stated}, not in `{datum}`",
                    stated,
                    datum
                )));
            }
        }
        let placement =
            MapPlacement::of(&system, None).map_err(|refusal| refused(refusal.to_string()))?;
        let Some(standing) = self.standing(call, object)? else {
            return Ok(no_level(object));
        };
        let (low, high) = standing.range;
        let scale = placement.scale();
        let offset = placement.offset_metres()[2];
        let (lower, upper) = super::bounds(
            super::span(low.min(low * scale), high.max(high * scale))
                .plus(super::span(offset, offset)),
        )?;
        // One is stated, not computed, so it is compared exactly.
        #[allow(clippy::float_cmp)]
        let unscaled = scale == 1.0;
        Ok(Answer::Value(
            lower,
            upper,
            Some(QuantityDimension::Length),
            format!(
                "{name}:{object};{};{}",
                standing.cited,
                system.evidence().locator
            ),
            standing.exact && unscaled,
        ))
    }

    /// The refusal of a terrain measurement.
    pub(super) fn terrain_refused(
        name: &str,
        object: &ObjectId,
        error: &TerrainError,
    ) -> PropertyResolutionError {
        match error {
            TerrainError::InvalidMeasurement | TerrainError::ResponseRequestMismatch => {
                PropertyResolutionError::InvalidValue
            }
            other => Self::unavailable(name, object, &other.to_string()),
        }
    }

    fn terrain_placement(
        &self,
        name: &str,
        object: &ObjectId,
        surface: &TerrainSurfaceStatement,
    ) -> Result<Placement, PropertyResolutionError> {
        let context = (&self.origins, self.coordinates.as_ref());
        placement_of(context, name, object, surface)
    }

    /// The objects whose footprints make `object`'s outline.
    fn outline_objects(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<Vec<ObjectId>, PropertyResolutionError> {
        let name = call.name();
        let Some(MeasuredArgument::SourceKind(kinds)) = call.argument("outline") else {
            return Ok(vec![object.clone()]);
        };
        let kinds: Vec<&str> = kinds.split(',').map(str::trim).collect();
        let mut found = Vec::new();
        for (candidate, held) in self.kinds.iter() {
            for kind in &kinds {
                let matched = held.eq_ignore_ascii_case(kind)
                    || (self.hierarchy.is_some()
                        && self
                            .is_kind(candidate, kind)
                            .map_err(|error| Self::unavailable(name, object, &error))?);
                if matched {
                    found.push(candidate.clone());
                    break;
                }
            }
        }
        if let Some(MeasuredArgument::Path(steps)) = call.argument("outline_path") {
            let steps: Vec<PathSegment> = steps
                .iter()
                .map(|step| PathSegment::parse(step))
                .collect::<Result<_, _>>()
                .map_err(|_| PropertyResolutionError::InvalidRequest)?;
            let (reached, _) = self.reach(name, &steps, object)?;
            found.retain(|candidate| reached.contains(candidate) || candidate == object);
        } else {
            found.retain(|candidate| candidate.source == object.source);
        }
        if found.is_empty() {
            return Err(Self::unavailable(
                name,
                object,
                "no object of the outline's kinds is selected",
            ));
        }
        Ok(found)
    }

    /// The mean terrain elevation along `object`'s outline, in the model's
    /// heights: its bounds, exactness and locator.
    fn mean_terrain(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        service: &TerrainServiceHandle,
        kind: TerrainKind,
        placement: Placement,
    ) -> Result<(f64, f64, bool, String), PropertyResolutionError> {
        let name = call.name();
        let objects = self.outline_objects(call, object)?;
        let outline = self
            .plan
            .as_ref()
            .ok_or_else(|| Self::missing(name, "plan-area"))?
            .measure_footprint_outline(&objects)
            .map_err(|error| {
                Self::unavailable(
                    name,
                    object,
                    &message!("its outline cannot be traced: {error}", error),
                )
            })?;
        let rings = outline
            .rings()
            .iter()
            .map(|ring| ring.iter().map(|point| placement.plan(*point)).collect())
            .collect();
        let request = TerrainOutlineRequest::try_new(
            kind,
            rings,
            placement.length(outline.deviation_metres()),
        )
        .map_err(|error| Self::terrain_refused(name, object, &error))?;
        let mean = service
            .measure_mean_elevation(&request)
            .map_err(|error| Self::terrain_refused(name, object, &error))?;
        let (lower, upper) = placement.height(&mean)?;
        Ok((
            lower,
            upper,
            mean.is_exact() && outline.evidence().exact,
            format!("{};{}", mean.locator(), outline.evidence().locator),
        ))
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn parameters_that_do_not_go_together_are_refused() {
        for (name, expected) in [
            (
                "above_terrain;terrain=original;of=level;reference=beneath",
                "only `of=point`",
            ),
            (
                "above_terrain;terrain=original;of=point;reference=beneath;outline=IfcSlab",
                "no `outline`",
            ),
            (
                "above_terrain;terrain=original;of=point;path=contains:backward",
                "only `of=level`",
            ),
            (
                "mean_terrain_height;terrain=original;outline_path=contains:backward",
                "taken only with `outline`",
            ),
        ] {
            let refused = super::super::parse(name).unwrap_err();
            assert!(refused.contains(expected), "{name}: {refused}");
        }
        for name in [
            "above_terrain;terrain=original;of=point;reference=beneath",
            "above_terrain;terrain=finished;of=level;path=contains:backward;outline=IfcSlab",
            "mean_terrain_height;terrain=original;outline=IfcSlab;outline_path=contains:backward",
        ] {
            assert!(super::super::parse(name).is_ok(), "{name}");
        }
        assert!(
            super::super::parse("above_terrain;of=point").is_err(),
            "a ground is named"
        );
    }
}
