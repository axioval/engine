//! `layer_junctions` (#640): as exact as both bodies, and undecided where a gap
//! as wide as the joint may or may not be closed.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    BodySurface, BodyVolume, Bounds3, CapabilityRegistry, GeometryFidelity, LayerAxis,
    LayerDirection, LayerSense, MaterialLayer, MaterialLayerError, MaterialLayerService,
    MaterialLayerServiceHandle, MaterialLayers, MeasuredMember, Measurement, MemberValue,
    MetricDirection, MetricFrame, MetricPoint, ObjectBounds, ObjectFrame, ObjectFrameError,
    ObjectFrameService, ObjectFrameServiceHandle, ObjectFront, ProximityError, ProximityEvidence,
    ProximityRequest, ProximityService, ProximityServiceHandle, SourceSnapshot, VolumeInterval,
    measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::runtime::snapshot;
use common::{Model, id, source};

/// Two walls in a row, half a millimetre apart, of wool and brick.
struct Walls(f64, Vec<SourceSnapshot>);

fn part(object: &ObjectId) -> [[f64; 2]; 3] {
    let x = if *object == id("a") {
        [0.0, 4.0]
    } else {
        [4.0005, 8.0]
    };
    [x, [0.0, 0.3], [0.0, 3.0]]
}

impl Walls {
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

impl ProximityService for Walls {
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
        let volume = VolumeInterval::exact(1.0)?;
        BodyVolume::try_new(object.clone(), volume, self.fidelity(), evidence)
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

impl MaterialLayerService for Walls {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.1
    }

    fn material_layers(&self, object: &ObjectId) -> Result<MaterialLayers, MaterialLayerError> {
        let layer = |material: &str, thickness| MaterialLayer {
            locator: format!("#{material}"),
            material: Some(material.into()),
            name: None,
            category: None,
            thickness: Ok(thickness),
            ventilated: None,
            priority: None,
        };
        MaterialLayers::try_new(
            object.clone(),
            vec![layer("wool", 0.12), layer("brick", 0.18)],
            Some(LayerDirection {
                axis: LayerAxis::Second,
                sense: LayerSense::Positive,
            }),
            Evidence::exact(source(), "layers"),
        )
    }
}

impl ObjectFrameService for Walls {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.1
    }

    fn object_frame(&self, object: &ObjectId) -> Result<ObjectFrame, ObjectFrameError> {
        let [right, forward, up] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .map(|axis| MetricDirection::try_new(axis).unwrap());
        ObjectFrame::try_new(
            object.clone(),
            MetricFrame::try_new(
                MetricPoint::try_new(object.clone(), [0.0; 3]).unwrap(),
                right,
                forward,
                up,
            )
            .unwrap(),
            ObjectFront::NotStated,
            Evidence::exact(source(), "placement"),
        )
    }
}

fn ask(deviation: f64) -> MeasuredMember {
    let (project, mut services) = Model::default()
        .object("a", "wall")
        .object("b", "wall")
        .services();
    let walls = || Arc::new(Walls(deviation, vec![snapshot()]));
    services
        .register(ProximityServiceHandle::new(walls()))
        .unwrap();
    services
        .register(MaterialLayerServiceHandle::new(walls()))
        .unwrap();
    services
        .register(ObjectFrameServiceHandle::new(walls()))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let list = "layer_junctions;with=wall;layer=wool";
    let mut found = measured_members(&services, &id("a"), list).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

#[test]
fn a_junction_is_as_exact_as_both_bodies() {
    for deviation in [0.0, 0.001] {
        let found = ask(deviation);
        assert_eq!(found.exact, deviation <= 0.0);
        let touches = &found.fields["touches"];
        if deviation > 0.0 {
            assert!(matches!(touches, MemberValue::Undecided { .. }));
        } else {
            assert!(matches!(touches, MemberValue::Truth { value: true, .. }));
        }
        let MemberValue::Measured(
            Measurement::Rounded { lower, upper, .. } | Measurement::Cited { lower, upper, .. },
        ) = &found.fields["length"]
        else {
            panic!("{found:?}")
        };
        assert!(*upper >= 3.0 - 1e-6 && (*lower > 2.9) == (deviation <= 0.0));
    }
}
