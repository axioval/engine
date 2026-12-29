//! The water a surface holds (#641): as exact as the bodies round it, and not
//! told where whether something stands round it is undecided.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    BodySurface, BodyVolume, Bounds3, CapabilityRegistry, GeometryFidelity, MeasuredMember,
    Measurement, MemberValue, ObjectBounds, ProximityError, ProximityEvidence, ProximityRequest,
    ProximityService, ProximityServiceHandle, VolumeInterval, measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

/// A floor 4 m by 3 m and a wall 0.4 m high on each side of it, drawn within a
/// deviation.
struct Bund(f64);

const PARTS: [(&str, [[f64; 2]; 3]); 5] = [
    ("floor", [[0.0, 4.0], [0.0, 3.0], [-0.2, 0.0]]),
    ("west", [[-0.2, 0.0], [-0.2, 3.2], [-0.2, 0.4]]),
    ("east", [[4.0, 4.2], [-0.2, 3.2], [-0.2, 0.4]]),
    ("south", [[0.0, 4.0], [-0.2, 0.0], [-0.2, 0.4]]),
    ("north", [[0.0, 4.0], [3.0, 3.2], [-0.2, 0.4]]),
];

fn part(object: &ObjectId) -> [[f64; 2]; 3] {
    PARTS
        .iter()
        .find(|(name, _)| id(name) == *object)
        .map(|(_, part)| *part)
        .unwrap()
}

impl ProximityService for Bund {
    fn bounds(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        let part = part(object);
        ObjectBounds::try_new(
            object.clone(),
            Bounds3::try_new(part.map(|[low, _]| low), part.map(|[_, high]| high))?,
            GeometryFidelity::Exact,
        )
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        unreachable!("no proximity is asked for")
    }

    fn measure_body_volume(&self, object: &ObjectId) -> Result<BodyVolume, ProximityError> {
        let mut evidence = Evidence::exact(source(), "volume");
        evidence.exact = self.0 <= 0.0;
        BodyVolume::try_new(
            object.clone(),
            VolumeInterval::exact(1.0)?,
            self.fidelity(),
            evidence,
        )
    }

    fn body_surface(&self, object: &ObjectId) -> Result<BodySurface, ProximityError> {
        let part = part(object);
        let points = (0..8_usize)
            .map(|index| [0, 1, 2].map(|axis| part[axis][(index >> axis) & 1]))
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

impl Bund {
    fn fidelity(&self) -> GeometryFidelity {
        if self.0 > 0.0 {
            GeometryFidelity::Tessellated {
                chord_deviation_metres: self.0,
            }
        } else {
            GeometryFidelity::Exact
        }
    }
}

fn ask(deviation: f64, list: &str) -> Vec<MeasuredMember> {
    let (project, mut services) = Model::default()
        .object("floor", "slab")
        .object("west", "wall")
        .object("east", "wall")
        .object("south", "wall")
        .object("north", "wall")
        .services();
    services
        .register(ProximityServiceHandle::new(Arc::new(Bund(deviation))))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    measured_members(&services, &id("floor"), list).unwrap()
}

fn bounds(member: &MeasuredMember, field: &str) -> (f64, f64) {
    match &member.fields[field] {
        MemberValue::Measured(
            Measurement::Rounded { lower, upper, .. }
            | Measurement::Cited { lower, upper, .. }
            | Measurement::Value { lower, upper, .. },
        ) => (*lower, *upper),
        other => panic!("{field}: {other:?}"),
    }
}

#[test]
fn a_basin_is_as_exact_as_the_bodies_round_it() {
    for deviation in [0.0, 0.002] {
        let found = ask(deviation, "water_basins;with=wall");
        let [basin] = &found[..] else {
            panic!("{found:?}")
        };
        assert_eq!(basin.exact, deviation <= 0.0);
        for (field, value) in [
            ("volume", 4.8),
            ("depth", 0.4),
            ("level", 0.4),
            ("area", 12.0),
        ] {
            let (low, high) = bounds(basin, field);
            assert!(low <= value + 1e-9 && value <= high + 1e-9, "{field}");
            assert_eq!(high - low > 1e-6, deviation > 0.0, "{field}: {low} {high}");
        }
    }
}

#[test]
fn a_floor_without_walls_holds_nothing() {
    assert!(ask(0.0, "water_basins;with=column").is_empty());
}
