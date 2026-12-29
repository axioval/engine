//! `embedded_stretches` (#638) of a bar and a wall handed out as told: as exact
//! as the wall's surface, and refused where that is not measured.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    BodySurface, Bounds3, CapabilityRegistry, GeometryFidelity, MeasuredMember, Measurement,
    MemberAxes, MemberAxis, MemberAxisError, MemberAxisService, MemberAxisServiceHandle,
    MemberValue, ObjectBounds, ProximityError, ProximityEvidence, ProximityRequest,
    ProximityService, ProximityServiceHandle, measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

/// A bar from x = 0 to 1 m; a wall from x = 0.6 to 0.8 m, off by a deviation;
/// one far away, and one without a surface.
struct Site(f64);

impl MemberAxisService for Site {
    fn member_axes(&self, object: &ObjectId) -> Result<MemberAxes, MemberAxisError> {
        MemberAxes::try_new(
            object.clone(),
            vec![MemberAxis::straight([0.0; 3], [1.0, 0.0, 0.0], Some(0.01))],
            0.0,
            Evidence::exact(source(), "axis"),
        )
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

fn at(object: &ObjectId) -> f64 {
    if object.local_id == "far" { 50.0 } else { 0.6 }
}

impl ProximityService for Site {
    fn bounds(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        let x = at(object);
        ObjectBounds::try_new(
            object.clone(),
            Bounds3::try_new([x, -1.0, -1.0], [x + 0.2, 1.0, 1.0])?,
            self.fidelity(),
        )
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        unreachable!("no proximity is asked for")
    }

    fn body_surface(&self, object: &ObjectId) -> Result<BodySurface, ProximityError> {
        assert_ne!(object.local_id, "far", "it lies apart from the bar");
        if object.local_id == "bare" {
            return Err(ProximityError::Unmeasured("not meshed".into()));
        }
        let x = at(object);
        let corner = |i: usize| {
            [
                if i & 1 == 0 { x } else { x + 0.2 },
                if i & 2 == 0 { -1.0 } else { 1.0 },
                if i & 4 == 0 { -1.0 } else { 1.0 },
            ]
        };
        let sides: [[u32; 4]; 6] = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        BodySurface::try_new(
            object.clone(),
            (0..8).map(corner).collect(),
            sides
                .iter()
                .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
                .collect(),
            self.fidelity(),
        )
    }
}

fn ask(deviation: f64, kinds: &str) -> Result<Vec<MeasuredMember>, String> {
    let (project, mut services) = Model::default()
        .object("bar", "bar")
        .object("wall", "wall")
        .object("far", "wall")
        .object("bare", "slab")
        .services();
    let site = Arc::new(Site(deviation));
    services
        .register(MemberAxisServiceHandle::new(site.clone()))
        .unwrap();
    services
        .register(ProximityServiceHandle::new(site))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let list = format!("embedded_stretches;in={kinds}");
    measured_members(&services, &id("bar"), &list).map_err(|error| error.to_string())
}

#[test]
fn the_stretches_are_as_exact_as_the_surface_they_meet() {
    for deviation in [0.0, 0.01] {
        let found = ask(deviation, "wall").unwrap();
        let expected = [(false, 0.6, 1.0), (true, 0.2, 2.0), (false, 0.2, 1.0)];
        assert_eq!(found.len(), expected.len());
        for (stretch, (inside, length, ends)) in found.iter().zip(expected) {
            assert_eq!(stretch.exact, deviation <= 0.0);
            assert!(matches!(
                stretch.fields["inside"],
                MemberValue::Truth { value, .. } if value == inside
            ));
            let MemberValue::Measured(
                Measurement::Rounded { lower, upper, .. } | Measurement::Cited { lower, upper, .. },
            ) = &stretch.fields["length"]
            else {
                panic!("{stretch:?}")
            };
            // Off once for each end that meets the wall.
            let off = deviation * ends;
            assert!((lower - length + off).abs() < 1e-9 && (upper - length - off).abs() < 1e-9);
        }
    }
}

#[test]
fn a_body_the_member_may_run_in_must_be_measured() {
    let why = ask(0.0, "slab").unwrap_err();
    assert!(why.contains("not meshed"), "{why}");
    assert!(ask(0.0, "bar").unwrap().is_empty());
}
