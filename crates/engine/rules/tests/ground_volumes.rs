//! Volumes between heights, beside the ground and of what is dug (#645): as
//! exact as the body and the terrain.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    BodySurface, BodyVolume, CapabilityRegistry, GeometryFidelity, ObjectBounds, ProximityError,
    ProximityEvidence, ProximityRequest, ProximityService, ProximityServiceHandle, TerrainFrame,
    TerrainKind, TerrainServiceHandle, TerrainSurface, TinTerrain, VolumeInterval,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

/// A block 10 m by 6 m from -1 m to 5 m, its volume known within a bound.
struct Block(f64);

impl ProximityService for Block {
    fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        unreachable!("no bounds are asked for")
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        unreachable!("no proximity is asked for")
    }

    fn measure_body_volume(&self, object: &ObjectId) -> Result<BodyVolume, ProximityError> {
        let mut evidence = Evidence::exact(source(), "volume");
        evidence.exact = self.0 <= 0.0;
        let volume = VolumeInterval::try_new(360.0 - self.0, 360.0 + self.0)?;
        BodyVolume::try_new(object.clone(), volume, self.fidelity(), evidence)
    }

    fn body_surface(&self, object: &ObjectId) -> Result<BodySurface, ProximityError> {
        let points = (0..8)
            .map(|index| {
                let at =
                    |bit: usize, low: f64, high: f64| if index & bit == 0 { low } else { high };
                [at(1, 0.0, 10.0), at(2, 0.0, 6.0), at(4, -1.0, 5.0)]
            })
            .collect();
        let faces = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ]
        .iter()
        .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect();
        BodySurface::try_new(object.clone(), points, faces, self.fidelity())
    }
}

impl Block {
    fn fidelity(&self) -> GeometryFidelity {
        if self.0 > 0.0 {
            GeometryFidelity::Tessellated {
                chord_deviation_metres: 0.001,
            }
        } else {
            GeometryFidelity::Exact
        }
    }
}

fn ground(kind: TerrainKind, from: f64, to: f64, accuracy: f64) -> TerrainSurface {
    TerrainSurface::try_new(
        kind,
        "ground",
        TerrainFrame::Model,
        None,
        accuracy,
        ("ground.xml", "ab"),
        &[
            [0.0, 0.0, from],
            [10.0, 0.0, to],
            [10.0, 10.0, to],
            [0.0, 10.0, from],
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
    .unwrap()
}

/// `value` of the block, its volume known within `off`, over ground rising from
/// 0 to 1 m and levelled at half a metre, known within `accuracy`.
fn ask(off: f64, accuracy: f64, value: &str) -> ((f64, f64), bool) {
    let (project, mut services) = Model::default().object("block", "slab").services();
    let terrain = TinTerrain::try_new(vec![
        ground(TerrainKind::Original, 0.0, 1.0, accuracy),
        ground(TerrainKind::Finished, 0.5, 0.5, 0.0),
    ]);
    services
        .register(TerrainServiceHandle::new(Arc::new(terrain.unwrap())))
        .unwrap();
    services
        .register(ProximityServiceHandle::new(Arc::new(Block(off))))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    common::measured_cited(&services, &project, &id("block"), value)
        .unwrap()
        .unwrap()
}

fn holds(((low, high), _): ((f64, f64), bool), value: f64, by: f64) -> bool {
    (low - (value - by)).abs() < 1e-5 && (high - (value + by)).abs() < 1e-5
}

#[test]
fn a_volume_between_heights_is_as_exact_as_the_body() {
    for off in [0.0, 2.0] {
        let found = ask(off, 0.0, "volume_between;from=0;to=2");
        assert_eq!(found.1, off <= 0.0);
        assert!(holds(found, 120.0, off), "{found:?}");
    }
}

#[test]
fn volumes_beside_the_ground_are_as_exact_as_it_and_the_body() {
    for (off, accuracy) in [(0.0, 0.0), (2.0, 0.0), (0.0, 0.1)] {
        let by = off + 60.0 * accuracy;
        for (value, whole) in [
            ("volume_below_ground;terrain=original", 90.0),
            ("volume_above_ground;terrain=original", 270.0),
        ] {
            let found = ask(off, accuracy, value);
            assert_eq!(found.1, by <= 0.0, "{value}");
            assert!(holds(found, whole, by), "{value} {found:?}");
        }
    }
}

#[test]
fn what_is_dug_is_as_exact_as_both_grounds() {
    for accuracy in [0.0, 0.1] {
        for side in ["cut", "fill"] {
            let found = ask(0.0, accuracy, &format!("earthwork_volume;side={side}"));
            assert_eq!(found.1, accuracy <= 0.0);
            let ((low, high), _) = found;
            assert!(low <= 7.5 + 1e-6 && high >= 7.5 - 1e-6, "{found:?}");
            assert!(high - low < 60.0 * accuracy + 1e-5, "{found:?}");
        }
    }
}
