//! How much of a body lies between two heights, below the ground and above it,
//! and what is dug or filled beneath it (#645): the values `volume_between`,
//! `volume_below_ground`, `volume_above_ground` and `earthwork_volume`.

use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{ObjectId, QuantityDimension};

use super::Measures;
use super::provider::{MeasuredProvider, Measurement};
use super::terrain::placement_of;
use crate::RuleContext;
use crate::coordinate_system::CoordinateSystemServiceHandle;
use crate::local_origin::LocalOrigins;
use crate::properties::PropertyResolutionError;
use crate::proximity::{BodySurface, ProximityServiceHandle};
use crate::terrain::{TerrainKind, TerrainServiceHandle, TerrainVolumeRequest, volume_below};

const BETWEEN: &str = "volume_between";
const BELOW: &str = "volume_below_ground";
const ABOVE: &str = "volume_above_ground";
const EARTHWORK: &str = "earthwork_volume";

/// Measures volumes beside heights and the ground.
#[derive(Clone, Copy, Debug, Default)]
pub struct TerrainVolumeMeasures;

type Bounds = (f64, f64);

/// A closed body's faces and its volume.
struct Solid {
    faces: Vec<[[f64; 3]; 3]>,
    /// How much more or less than what the faces weigh it may hold: items
    /// weighed twice where they share material, chords of a curved face.
    twice: f64,
    missed: f64,
    volume: Bounds,
    exact: bool,
    locator: String,
}

fn faces(body: &BodySurface) -> Result<Vec<[[f64; 3]; 3]>, PropertyResolutionError> {
    let corner = |index: u32| {
        usize::try_from(index)
            .ok()
            .and_then(|index| body.positions().get(index))
            .copied()
            .ok_or(PropertyResolutionError::InvalidValue)
    };
    body.triangles()
        .iter()
        .map(|&[a, b, c]| Ok([corner(a)?, corner(b)?, corner(c)?]))
        .collect()
}

fn solid(
    name: &str,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Solid, PropertyResolutionError> {
    let refused = |why: String| Measures::unavailable(name, object, &why);
    let proximity = context
        .services
        .get::<ProximityServiceHandle>()
        .ok_or_else(|| Measures::missing(name, "proximity"))?;
    let measured = proximity
        .measure_body_volume(object)
        .map_err(|error| refused(error.to_string()))?;
    let volume = (
        measured.volume().lower_cubic_metres(),
        measured.volume().upper_cubic_metres(),
    );
    let mut faces = faces(
        &proximity
            .body_surface(object)
            .map_err(|error| refused(error.to_string()))?,
    )?;
    let top = faces
        .iter()
        .flatten()
        .map(|corner| corner[2])
        .fold(f64::NEG_INFINITY, f64::max);
    let mut whole = volume_below(&faces, top + 1.0);
    // Faces turned inwards weigh the other way.
    if whole < 0.0 {
        for face in &mut faces {
            face.swap(1, 2);
        }
        whole = -whole;
    }
    Ok(Solid {
        faces,
        twice: (whole - volume.0).max(0.0),
        missed: (volume.1 - whole).max(0.0),
        volume,
        exact: measured.evidence().exact,
        locator: measured.evidence().locator.clone(),
    })
}

impl Solid {
    /// A part of the body the faces weigh as `part`, whatever they weigh wrong
    /// lying in it or not.
    fn holds(&self, (low, high): Bounds) -> Bounds {
        (
            (low - self.twice).max(0.0),
            (high + self.missed).clamp(0.0, self.volume.1),
        )
    }
}

fn cubic((lower, upper): Bounds, exact: bool, locator: String) -> Measurement {
    let dimension = Some(QuantityDimension::Volume);
    let lower = lower.min(upper);
    if exact && upper - lower <= 1.0e-6 * upper.max(1.0) {
        Measurement::Rounded {
            lower,
            upper,
            dimension,
            locator,
        }
    } else {
        Measurement::Cited {
            lower,
            upper,
            dimension,
            locator,
            exact,
        }
    }
}

fn between(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Measurement, PropertyResolutionError> {
    let height = |key: &str| match call.argument(key) {
        Some(MeasuredArgument::Length(height)) => Some(*height),
        _ => None,
    };
    let (from, to) = (height("from"), height("to"));
    if from.zip(to).is_some_and(|(from, to)| from > to) {
        return Err(PropertyResolutionError::InvalidArgument(message!(
            "`{BETWEEN}`: `from` lies above `to`",
            BETWEEN
        )));
    }
    let body = solid(BETWEEN, object, context)?;
    let below = |height: Option<f64>, without: f64| {
        height.map_or(without, |height| volume_below(&body.faces, height))
    };
    let whole = body.volume.0 + body.twice;
    let part = below(to, whole) - below(from, 0.0);
    Ok(cubic(
        body.holds((part, part)),
        body.exact,
        format!("{BETWEEN}:{object};{}", body.locator),
    ))
}

fn kind(call: &MeasuredCall, key: &str) -> Result<TerrainKind, PropertyResolutionError> {
    call.choice(key)
        .and_then(TerrainKind::parse)
        .ok_or(PropertyResolutionError::InvalidRequest)
}

/// Beside the ground: the body itself, or the ground beneath it.
fn beside(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Measurement, PropertyResolutionError> {
    let name = call.name();
    let services = context.services;
    let terrain = services
        .get::<TerrainServiceHandle>()
        .ok_or_else(|| Measures::missing(name, "terrain"))?;
    let refused = |error| Measures::terrain_refused(name, object, &error);
    let earthwork = name == EARTHWORK;
    let from = if earthwork {
        TerrainKind::Original
    } else {
        kind(call, "terrain")?
    };
    let surface = terrain.surface(from).map_err(refused)?;
    let origins = services.get::<LocalOrigins>().cloned().unwrap_or_default();
    let coordinates = services.get::<CoordinateSystemServiceHandle>();
    let placement = placement_of((&origins, coordinates), name, object, &surface)?;
    let placed = |faces: &[[[f64; 3]; 3]]| -> Vec<[[f64; 3]; 3]> {
        faces
            .iter()
            .map(|face| {
                face.map(|[x, y, z]| {
                    let [x, y] = placement.plan([x, y]);
                    [x, y, placement.raised(z)]
                })
            })
            .collect()
    };
    // The map's plan lengths, two of which every volume holds.
    let scale = placement.length(1.0) * placement.length(1.0);
    let back = |(low, high): Bounds| (low / scale, high / scale);
    if earthwork {
        let body = context
            .services
            .get::<ProximityServiceHandle>()
            .ok_or_else(|| Measures::missing(name, "proximity"))?
            .body_surface(object)
            .map_err(|error| Measures::unavailable(name, object, &error.to_string()))?;
        let kinds = (TerrainKind::Original, TerrainKind::Finished);
        let [cut, fill] = terrain
            .measure_earthworks(kinds, &placed(&faces(&body)?))
            .map_err(refused)?;
        let exact = body.fidelity().is_exact()
            && surface.accuracy_metres() <= 0.0
            && terrain
                .surface(TerrainKind::Finished)
                .map_err(refused)?
                .accuracy_metres()
                <= 0.0;
        let told = if call.choice("side") == Some("cut") {
            cut
        } else {
            fill
        };
        return Ok(cubic(
            back(told),
            exact,
            format!("{name}:{object};{}", surface.locator()),
        ));
    }
    let body = solid(name, object, context)?;
    let found = terrain
        .measure_volume(&TerrainVolumeRequest {
            kind: from,
            triangles: placed(&body.faces),
            within: placement.rounding(),
        })
        .map_err(refused)?;
    let told = if name == BELOW {
        found.below
    } else {
        found.above
    };
    Ok(cubic(
        body.holds(back(told)),
        body.exact && surface.accuracy_metres() <= 0.0,
        format!("{name}:{object};{};{}", body.locator, found.locator),
    ))
}

impl MeasuredProvider for TerrainVolumeMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[BETWEEN, BELOW, ABOVE, EARTHWORK]
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        if call.name() == BETWEEN {
            between(call, object, context)
        } else {
            beside(call, object, context)
        }
    }
}
