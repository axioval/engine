//! What walks over one level share, as derivations of the check's store
//! (ADR 0006, #546): the level's free region ([`FreeLevels`]) and what is
//! left of it for a body's centre ([`ErodedLevels`]).
//!
//! Every query from every space of a level measured the level's free region
//! again, and a body's walk eroded that whole region again for each target
//! it tried, so the walks between the spaces of a level took time about the
//! cube of their number.

use std::any::TypeId;
use std::sync::Arc;

use axioval_engine::{
    DerivationError, DerivationKind, DerivationStore, DerivationVersion, Inputs,
    MetricRoutingServiceHandle, Precision,
};
use axioval_ir::ObjectId;

use super::{Level, Over, Routing};
use crate::derivations::{self, AXIOLID_CORE, AXIOLID_MESH, AXIOLID_OVERLAY};
use crate::walkable::{Plan, witness_erosion};

/// What obstructs a level besides or instead of every measured body that is
/// neither a surface nor a portal.
#[derive(Clone, Copy, Default)]
pub(super) struct Against<'a> {
    /// Bodies that obstruct too, whatever they are declared.
    pub(super) avoided: &'a [ObjectId],
    /// The one body left out.
    pub(super) without: Option<&'a ObjectId>,
}

/// Everything a level's free region is measured from (#439): the routing
/// state (by identity: the geometry and the declarations, and so what they
/// prepare), the level's floors and the portals opened between or from
/// them (by their positions in what is prepared), the band above the
/// floors by its bits, what obstructs, and the precision class (#438); the
/// kind's version beside it. The overlay is exact, so every reader asks
/// Exact.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct FreeKey {
    routing: Over,
    floors: Vec<usize>,
    opened: Vec<usize>,
    /// The maximum step and the clear height.
    band: [u64; 2],
    avoided: Vec<ObjectId>,
    without: Option<ObjectId>,
    precision: Precision,
}

/// A level's free region, compared by identity in a key over it.
pub(super) type Free = Arc<Plan>;

/// The derivation kind of levels' free regions.
pub(crate) struct FreeLevels;

impl DerivationKind for FreeLevels {
    const NAME: &'static str = "routing level";
    /// Bumped whenever the same key could measure another region: the
    /// obstacles' band footprints, the corridors or the overlay changing
    /// what they return.
    const VERSION: DerivationVersion =
        DerivationVersion::new(2, &[AXIOLID_CORE, AXIOLID_MESH, AXIOLID_OVERLAY]);
    type Key = FreeKey;
    /// A level whose free region is not known refuses every walk alike.
    type Value = Result<Free, String>;

    fn build(key: &FreeKey, _: &Inputs<'_>) -> Result<Self::Value, DerivationError> {
        let routing = &key.routing.0;
        Ok(routing.free(&routing.prepared(), key))
    }

    fn precision(key: &FreeKey) -> Option<Precision> {
        Some(key.precision)
    }

    fn size_hint(value: &Self::Value) -> Option<usize> {
        Some(
            value
                .as_ref()
                .map_or_else(String::len, |region| region.bytes()),
        )
    }

    fn keep_bytes() -> Option<u64> {
        Some(derivations::keep_bytes())
    }

    /// Read for the metric-routing service's requests alone.
    fn read_through() -> Option<Vec<TypeId>> {
        Some(vec![TypeId::of::<MetricRoutingServiceHandle>()])
    }
}

impl FreeKey {
    pub(super) fn floors(&self) -> &[usize] {
        &self.floors
    }

    pub(super) fn opened(&self) -> &[usize] {
        &self.opened
    }

    /// The maximum step and the clear height.
    pub(super) fn band(&self) -> (f64, f64) {
        let [step, height] = self.band.map(f64::from_bits);
        (step, height)
    }

    pub(super) fn against(&self) -> Against<'_> {
        Against {
            avoided: &self.avoided,
            without: self.without.as_ref(),
        }
    }
}

/// `level`'s free region in the band between `step` and `height` above its
/// floors, its ends opened with `ends`: the check's, measured once for every
/// request and thread reading it; outside a check, for this read alone.
pub(super) fn free(
    routing: &Arc<Routing>,
    level: &Level,
    against: Against<'_>,
    (step, height): (f64, f64),
    ends: bool,
) -> Result<Free, String> {
    let mut opened = level.crossings.clone();
    if ends {
        opened.extend(&level.ends);
    }
    DerivationStore::derive_current::<FreeLevels>(&FreeKey {
        routing: Over(Arc::clone(routing)),
        floors: level.floors.iter().copied().collect(),
        opened,
        band: [step.to_bits(), height.to_bits()],
        avoided: against.avoided.to_vec(),
        without: against.without.cloned(),
        precision: Precision::Exact,
    })
    .map_err(|error| error.to_string())?
    .as_ref()
    .clone()
}

/// The region of `key` as `routing` measures it.
pub(super) fn same(routing: &Arc<Routing>, key: &FreeKey) -> Result<Free, String> {
    DerivationStore::derive_current::<FreeLevels>(&FreeKey {
        routing: Over(Arc::clone(routing)),
        ..key.clone()
    })
    .map_err(|error| error.to_string())?
    .as_ref()
    .clone()
}

/// Everything a level is eroded from: its free region (by identity: the key
/// holds it) and the body's radius by its bits.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct ErodedKey {
    free: derivations::Over<Plan>,
    radius: u64,
    precision: Precision,
}

/// The derivation kind of what [`witness`](crate::walkable::witness)
/// proposes a body's walks through.
pub(crate) struct ErodedLevels;

impl DerivationKind for ErodedLevels {
    const NAME: &'static str = "eroded level";
    /// Bumped whenever the same region could erode to another: the slack,
    /// the enclosing shapes or the overlay changing what they return.
    const VERSION: DerivationVersion = DerivationVersion::new(1, &[AXIOLID_CORE, AXIOLID_OVERLAY]);
    type Key = ErodedKey;
    type Value = Result<Arc<Plan>, String>;

    fn build(key: &ErodedKey, _: &Inputs<'_>) -> Result<Self::Value, DerivationError> {
        Ok(witness_erosion(&key.free.0, f64::from_bits(key.radius)).map(Arc::new))
    }

    fn precision(key: &ErodedKey) -> Option<Precision> {
        Some(key.precision)
    }

    fn size_hint(value: &Self::Value) -> Option<usize> {
        Some(
            value
                .as_ref()
                .map_or_else(String::len, |region| region.bytes()),
        )
    }

    fn keep_bytes() -> Option<u64> {
        Some(derivations::keep_bytes())
    }

    fn read_through() -> Option<Vec<TypeId>> {
        Some(vec![TypeId::of::<MetricRoutingServiceHandle>()])
    }
}

/// `free` eroded for a body of `radius`, kept as [`free`] is.
pub(super) fn eroded(free: &Free, radius: f64) -> Result<Arc<Plan>, String> {
    DerivationStore::derive_current::<ErodedLevels>(&ErodedKey {
        free: derivations::Over(Arc::clone(free)),
        radius: radius.to_bits(),
        precision: Precision::Exact,
    })
    .map_err(|error| error.to_string())?
    .as_ref()
    .clone()
}

#[cfg(test)]
mod tests {
    use axiolid_core::Point3;
    use axiolid_mesh::TriMesh;
    use axioval_engine::KeyCompleteness;
    use axioval_ir::SourceId;

    use super::*;
    use crate::geometry::AxiolidGeometry;
    use crate::metric_routing::AxiolidMetricRoutingService;

    fn source() -> SourceId {
        SourceId::new("cad", "m").unwrap()
    }

    fn id(local: &str) -> ObjectId {
        ObjectId::new(source(), local).unwrap()
    }

    /// A closed, outward-wound box.
    fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriMesh {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let positions = [z0, z1]
            .iter()
            .flat_map(|z| {
                [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|[x, y]| Point3::new(x, y, *z))
            })
            .collect();
        let indices = vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7,
            6, 3, 0, 4, 3, 4, 7,
        ];
        TriMesh::new(positions, indices)
    }

    /// Two rooms side by side, a table, a low sill and a lamp overhead, and
    /// a door out of the first room.
    fn routing(table: f64) -> Arc<Routing> {
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("a"), cuboid([0.0; 3], [4.0, 4.0, 3.0]))
            .with_mesh(id("b"), cuboid([4.0, 0.0, 0.0], [8.0, 4.0, 3.0]))
            .with_mesh(
                id("table"),
                cuboid([1.0, 1.0, 0.0], [1.0 + table, 2.0, 0.8]),
            )
            .with_mesh(id("sill"), cuboid([3.0, 3.0, 0.0], [3.5, 3.5, 0.1]))
            .with_mesh(id("lamp"), cuboid([5.0, 1.0, 2.1], [5.5, 1.5, 2.5]))
            .with_mesh(id("door"), cuboid([-0.2, 1.0, 0.0], [0.0, 2.0, 2.1]));
        AxiolidMetricRoutingService::new(geometry, source())
            .with_surface(id("a"))
            .with_surface(id("b"))
            .with_portal(id("door"))
            .routing
    }

    fn key(routing: &Arc<Routing>) -> FreeKey {
        FreeKey {
            routing: Over(Arc::clone(routing)),
            floors: vec![0, 1],
            opened: Vec::new(),
            band: [0.05_f64.to_bits(), 2.0_f64.to_bits()],
            avoided: Vec::new(),
            without: None,
            precision: Precision::Exact,
        }
    }

    fn area(value: &Result<Free, String>) -> String {
        match value {
            Ok(region) => format!("{:.6}", region.area()),
            Err(why) => format!("refused: {why}"),
        }
    }

    /// Every input a level's free region is measured from is in its key
    /// (#439).
    #[test]
    fn changing_any_input_of_a_routing_level_changes_its_key() {
        let one = routing(1.0);
        KeyCompleteness::<FreeLevels, _>::new(key(&one), area)
            .same("the same inputs", key(&one))
            .changes_value("the geometry", key(&routing(2.0)))
            .changes_value(
                "the floors",
                FreeKey {
                    floors: vec![0],
                    ..key(&one)
                },
            )
            .changes_value(
                "the portals opened",
                FreeKey {
                    opened: vec![0],
                    ..key(&one)
                },
            )
            .changes_value(
                "the maximum step",
                FreeKey {
                    band: [0.2_f64.to_bits(), 2.0_f64.to_bits()],
                    ..key(&one)
                },
            )
            .changes_value(
                "the clear height",
                FreeKey {
                    band: [0.05_f64.to_bits(), 2.3_f64.to_bits()],
                    ..key(&one)
                },
            )
            .changes_value(
                "what is avoided",
                FreeKey {
                    avoided: vec![id("door"), id("b")],
                    ..key(&one)
                },
            )
            .changes_value(
                "what is left out",
                FreeKey {
                    without: Some(id("table")),
                    ..key(&one)
                },
            )
            .precision(
                "the precision class",
                FreeKey {
                    precision: Precision::fast(1.0e-3),
                    ..key(&one)
                },
            )
            .check();
    }

    /// Every input a level is eroded from is in its key (#439).
    #[test]
    fn changing_any_input_of_an_eroded_level_changes_its_key() {
        let free = |table| {
            let routing = routing(table);
            Arc::new(routing.free(&routing.prepared(), &key(&routing)).unwrap())
        };
        let (one, other) = (free(1.0), free(2.0));
        let key = |free: &Free, radius: f64| ErodedKey {
            free: derivations::Over(Arc::clone(free)),
            radius: radius.to_bits(),
            precision: Precision::Exact,
        };
        KeyCompleteness::<ErodedLevels, _>::new(key(&one, 0.3), area)
            .same("the same inputs", key(&one, 0.3))
            .changes_value("the free region", key(&other, 0.3))
            .changes_value("the radius", key(&one, 0.4))
            .precision(
                "the precision class",
                ErodedKey {
                    precision: Precision::fast(1.0e-3),
                    ..key(&one, 0.3)
                },
            )
            .check();
    }
}
