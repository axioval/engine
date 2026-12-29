//! `terrain_distances` (#637) of a body handed out as told, over a plane
//! terrain: as exact as both are, and undecided where the ground does not
//! reach.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    BodySurface, CapabilityRegistry, GeometryFidelity, MeasuredMember, Measurement, MemberValue,
    ObjectBounds, ProximityError, ProximityEvidence, ProximityRequest, ProximityService,
    ProximityServiceHandle, TerrainFrame, TerrainKind, TerrainServiceHandle, TerrainSurface,
    TinTerrain, measured_members,
};
use axioval_ir::ObjectId;
use common::{Model, id};

/// A plate 2 m by 1 m at 5 m, open, its corners off by a deviation.
struct Plate(f64);

impl ProximityService for Plate {
    fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        unreachable!("no bounds are asked for")
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        unreachable!("no proximity is asked for")
    }

    fn body_surface(&self, object: &ObjectId) -> Result<BodySurface, ProximityError> {
        BodySurface::try_new(
            object.clone(),
            vec![
                [1.0, 1.0, 5.0],
                [3.0, 1.0, 5.0],
                [3.0, 2.0, 5.0],
                [1.0, 2.0, 5.0],
            ],
            vec![[0, 1, 2], [0, 2, 3]],
            if self.0 > 0.0 {
                GeometryFidelity::Tessellated {
                    chord_deviation_metres: self.0,
                }
            } else {
                GeometryFidelity::Exact
            },
        )
    }
}

/// Ground rising by half a metre per metre of x, from 0 m, over 10 m.
fn ask(deviation: f64, accuracy: f64, list: &str) -> Result<Vec<MeasuredMember>, String> {
    let (project, mut services) = Model::default().object("plate", "slab").services();
    let surface = TerrainSurface::try_new(
        TerrainKind::Original,
        "ground",
        TerrainFrame::Model,
        None,
        accuracy,
        ("ground.xml", "ab"),
        &[
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 5.0],
            [10.0, 10.0, 5.0],
            [0.0, 10.0, 0.0],
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
    .unwrap();
    services
        .register(TerrainServiceHandle::new(Arc::new(
            TinTerrain::try_new(vec![surface]).unwrap(),
        )))
        .unwrap();
    services
        .register(ProximityServiceHandle::new(Arc::new(Plate(deviation))))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    measured_members(&services, &id("plate"), list).map_err(|error| error.to_string())
}

fn bounds(member: &MeasuredMember, field: &str) -> (f64, f64) {
    match &member.fields[field] {
        MemberValue::Measured(
            Measurement::Rounded { lower, upper, .. } | Measurement::Cited { lower, upper, .. },
        ) => (*lower, *upper),
        other => panic!("{field}: {other:?}"),
    }
}

#[test]
fn the_distances_are_as_exact_as_the_body_and_the_terrain() {
    let list = "terrain_distances;terrain=original";
    for (deviation, accuracy) in [(0.0, 0.0), (0.02, 0.0), (0.0, 0.1), (0.02, 0.1)] {
        let found = ask(deviation, accuracy, list).unwrap();
        let [gap] = &found[..] else {
            panic!("{found:?}")
        };
        assert_eq!(gap.exact, deviation + accuracy <= 0.0);
        // Off by the accuracy, and by the deviation up and along the slope.
        let off = accuracy + deviation * 1.5;
        for (field, value) in [("least", 3.5), ("greatest", 4.5)] {
            let (low, high) = bounds(gap, field);
            assert!((low - value + off).abs() < 1e-9 && (high - value - off).abs() < 1e-9);
        }
        assert!((bounds(gap, "least_x").0 - 3.0).abs() < 0.2);
        assert!(matches!(
            gap.fields["whole"],
            MemberValue::Truth { value: true, .. }
        ));
    }
}

#[test]
fn a_terrain_not_supplied_is_said_by_name() {
    let why = ask(0.0, 0.0, "terrain_distances;terrain=finished").unwrap_err();
    assert!(why.contains("finished"), "{why}");
}
