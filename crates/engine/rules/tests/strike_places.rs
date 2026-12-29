//! Where lightning may strike (#656): as exact as the bodies.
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

/// A block 60 m wide and 10 m high with a mast 3 m high in its middle, drawn
/// within a deviation.
struct Site(f64);

const PARTS: [(&str, [[f64; 2]; 3]); 2] = [
    ("block", [[0.0, 60.0], [0.0, 60.0], [0.0, 10.0]]),
    ("mast", [[29.99, 30.01], [29.99, 30.01], [10.0, 13.0]]),
];

fn part(object: &ObjectId) -> [[f64; 2]; 3] {
    PARTS
        .iter()
        .find(|(name, _)| id(name) == *object)
        .map(|(_, part)| *part)
        .unwrap()
}

impl ProximityService for Site {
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

impl Site {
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
        .object("block", "slab")
        .object("mast", "mast")
        .services();
    services
        .register(ProximityServiceHandle::new(Arc::new(Site(deviation))))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    measured_members(&services, &id("block"), list).unwrap()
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
fn what_is_struck_is_as_exact_as_the_bodies() {
    let hand = 3600.0 - std::f64::consts::PI * (2.0 * 20.0 * 3.0 - 9.0);
    for deviation in [0.0, 0.002] {
        let found = ask(deviation, "strike_places;terminals=mast;radius=20;ground=0");
        assert_eq!(found.len(), 9, "{found:?}");
        assert!(found.iter().all(|part| part.exact == (deviation <= 0.0)));
        let (low, high) = found
            .iter()
            .filter(
                |part| matches!(&part.fields["part"], MemberValue::Text { text } if text == "face"),
            )
            .map(|part| bounds(part, "area"))
            .next()
            .unwrap();
        assert!(
            low <= hand + 0.5 && hand <= high + 0.5,
            "{low} {high} {hand}"
        );
    }
}
