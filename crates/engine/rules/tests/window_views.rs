//! What a room sees through its windows (#654): as exact as the bodies, and the
//! share of the floor never told to the digit.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    BodySurface, BodyVolume, Bounds3, CapabilityRegistry, GeometryFidelity, Measurement,
    MemberValue, ObjectBounds, ProximityError, ProximityEvidence, ProximityRequest,
    ProximityService, ProximityServiceHandle, ServiceRegistry, VolumeInterval, measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

/// A room 4 m by 6 m with a window in its wall 0.3 m thick and a wall 10 m
/// before it, drawn within a deviation.
struct Site(f64);

const PARTS: [(&str, [[f64; 2]; 3]); 3] = [
    ("room", [[0.0, 4.0], [0.0, 6.0], [0.0, 2.8]]),
    ("window", [[1.0, 3.0], [-0.3, -0.2], [0.8, 2.3]]),
    ("wall", [[-50.0, 54.0], [-10.4, -10.3], [0.0, 6.0]]),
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

fn services(deviation: f64) -> ServiceRegistry {
    let (project, mut services) = Model::default()
        .object("room", "space")
        .object("window", "window")
        .object("wall", "wall")
        .services();
    services
        .register(ProximityServiceHandle::new(Arc::new(Site(deviation))))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    services
}

fn value(deviation: f64, name: &str) -> ((f64, f64), bool) {
    let (project, _) = Model::default()
        .object("room", "space")
        .object("window", "window")
        .object("wall", "wall")
        .services();
    common::measured_cited(&services(deviation), &project, &id("room"), name)
        .unwrap()
        .unwrap()
}

#[test]
fn an_angle_of_view_is_as_exact_as_the_room_and_its_windows() {
    let hand = (2.5_f64 / 5.8).atan() - (0.5_f64 / 5.5).atan();
    for deviation in [0.0, 0.002] {
        let ((low, high), exact) = value(deviation, "view_angle;windows=window");
        assert!(
            low <= hand + 1e-3 && hand <= high + 1e-3,
            "{low} {high} {hand}"
        );
        assert_eq!(exact, deviation <= 0.0);
        assert!(high - low < 2e-4 + 20.0 * deviation);
    }
}

#[test]
fn the_share_seeing_the_sky_is_told_within_a_hundredth() {
    let hand = (1.45 * 10.3 - 5.15 * 0.3) / 3.7 / 6.0 - 0.15 / 24.0;
    for deviation in [0.0, 0.002] {
        let ((low, high), exact) = value(deviation, "sky_share;windows=window;obstacles=wall");
        assert!(low <= hand && hand <= high, "{low} {high} {hand}");
        assert!(
            !exact && high - low < 0.01 + 20.0 * deviation,
            "{low} {high}"
        );
    }
}

#[test]
fn a_view_reaches_as_exactly_as_what_stands_there_is_drawn() {
    for deviation in [0.0, 0.002] {
        let list = "window_views;windows=window;obstacles=wall";
        let found = measured_members(&services(deviation), &id("room"), list).unwrap();
        let [view] = &found[..] else {
            panic!("{found:?}")
        };
        assert_eq!(view.exact, deviation <= 0.0);
        let MemberValue::Measured(
            Measurement::Rounded { lower, upper, .. } | Measurement::Cited { lower, upper, .. },
        ) = &view.fields["distance"]
        else {
            panic!("{view:?}")
        };
        assert!(*lower <= 10.0 && 10.0 <= *upper + 1e-9);
        assert_eq!(upper - lower > 1e-6, deviation > 0.0);
    }
}
