//! `member_ends` (#655), `ladder_rungs` (#648) and `facing_gaps` (#649) over
//! bodies known within a stated bound.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    BodySurface, BodyVolume, Bounds3, CapabilityRegistry, ElevationInterval, GeometryFidelity,
    MeasuredMember, Measurement, MemberValue, ObjectBounds, PlanLength, PlanRectangle, PlanSpan,
    PlanSpanError, PlanSpanService, PlanSpanServiceHandle, ProximityError, ProximityEvidence,
    ProximityRequest, ProximityService, ProximityServiceHandle, RectangleOrientation,
    VerticalExtent, VerticalExtentError, VerticalExtentService, VerticalExtentServiceHandle,
    VolumeInterval, measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

/// A beam 4 m along x and, 10 mm from its far end, a wall; a ladder of two
/// rungs. Each body is known within the bound.
struct Bodies(f64);

fn block([x, y, z]: [[f64; 2]; 3]) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
    let points = (0..8)
        .map(|index| {
            let at = |bit: usize, [low, high]: [f64; 2]| if index & bit == 0 { low } else { high };
            [at(1, x), at(2, y), at(4, z)]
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
    (points, faces)
}

fn blocks(object: &ObjectId) -> Vec<[[f64; 2]; 3]> {
    match object.local_id.as_str() {
        "beam" => vec![[[0.0, 4.0], [0.0, 0.2], [2.7, 3.0]]],
        "wall" => vec![[[4.01, 4.3], [-2.0, 2.0], [0.0, 3.0]]],
        _ => vec![
            [[-0.02, 0.0], [0.0, 0.06], [0.0, 2.0]],
            [[0.4, 0.42], [0.0, 0.06], [0.0, 2.0]],
            [[0.0, 0.4], [0.01, 0.05], [0.25, 0.28]],
            [[0.0, 0.4], [0.01, 0.05], [0.53, 0.56]],
        ],
    }
}

impl Bodies {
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

impl ProximityService for Bodies {
    fn bounds(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        let [x, y, z] = blocks(object)[0];
        let bounds = Bounds3::try_new([x[0], y[0], z[0]], [x[1], y[1], z[1]])?;
        ObjectBounds::try_new(object.clone(), bounds, self.fidelity())
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        unreachable!("no proximity is asked for")
    }

    fn measure_body_volume(&self, object: &ObjectId) -> Result<BodyVolume, ProximityError> {
        let mut evidence = Evidence::exact(source(), "volume");
        evidence.exact = self.0 <= 0.0;
        let volume = VolumeInterval::try_new(1.0, 1.0)?;
        BodyVolume::try_new(object.clone(), volume, self.fidelity(), evidence)
    }

    fn body_surface(&self, object: &ObjectId) -> Result<BodySurface, ProximityError> {
        let (mut points, mut faces) = (Vec::new(), Vec::new());
        for part in blocks(object) {
            let from = u32::try_from(points.len()).unwrap();
            let (corners, sides) = block(part);
            points.extend(corners);
            faces.extend(
                sides
                    .into_iter()
                    .map(|face| face.map(|corner| corner + from)),
            );
        }
        BodySurface::try_new(object.clone(), points, faces, self.fidelity())
    }
}

impl PlanSpanService for Bodies {
    fn measure_diameter(&self, _: &ObjectId) -> Result<PlanLength, PlanSpanError> {
        unreachable!("no diameter is asked for")
    }

    fn measure_span(
        &self,
        _: &ObjectId,
        _: &ObjectId,
        _: PlanSpan,
    ) -> Result<PlanLength, PlanSpanError> {
        unreachable!("no span is asked for")
    }

    fn measure_rectangle(&self, object: &ObjectId) -> Result<PlanRectangle, PlanSpanError> {
        PlanRectangle::try_new(
            object.clone(),
            [2.0, 0.1],
            0.0,
            [[1.0, 0.0], [0.0, 1.0]],
            0.0,
            [(2.0, 2.0), (0.1, 0.1)],
            RectangleOrientation::Unique,
            Evidence::exact(source(), "rectangle"),
        )
    }
}

impl VerticalExtentService for Bodies {
    fn measure_vertical_extent(
        &self,
        object: &ObjectId,
    ) -> Result<VerticalExtent, VerticalExtentError> {
        VerticalExtent::try_new(
            object.clone(),
            ElevationInterval::exact(2.7)?,
            ElevationInterval::exact(3.0)?,
            Evidence::exact(source(), "extent"),
        )
    }
}

fn ask(off: f64, object: &str, list: &str) -> Vec<MeasuredMember> {
    let (project, mut services) = Model::default()
        .object("beam", "beam")
        .object("wall", "wall")
        .object("ladder", "ladder")
        .services();
    let bodies = Arc::new(Bodies(off));
    services
        .register(ProximityServiceHandle::new(bodies.clone()))
        .unwrap();
    services
        .register(PlanSpanServiceHandle::new(bodies.clone()))
        .unwrap();
    services
        .register(VerticalExtentServiceHandle::new(bodies))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    measured_members(&services, &id(object), list).unwrap()
}

fn bounds(member: &MeasuredMember, field: &str) -> Option<(f64, f64)> {
    match &member.fields[field] {
        MemberValue::Measured(
            Measurement::Rounded { lower, upper, .. }
            | Measurement::Cited { lower, upper, .. }
            | Measurement::Value { lower, upper, .. },
        ) => Some((*lower, *upper)),
        MemberValue::Measured(Measurement::Absent { .. }) => None,
        other => panic!("{field}: {other:?}"),
    }
}

fn near(found: Option<(f64, f64)>, low: f64, high: f64) -> bool {
    found.is_some_and(|(a, b)| (a - low).abs() < 1e-9 && (b - high).abs() < 1e-9)
}

#[test]
fn an_end_is_as_exact_as_the_bodies_there() {
    for off in [0.0, 0.001] {
        let ends = ask(off, "beam", "member_ends;with=wall");
        assert_eq!(ends.len(), 2);
        assert!(ends.iter().all(|end| end.exact == (off <= 0.0)));
        assert!(bounds(&ends[0], "ahead_gap").is_none());
        let gap = bounds(&ends[1], "ahead_gap");
        assert!(near(gap, 0.01 - 2.0 * off, 0.01 + 2.0 * off), "{gap:?}");
    }
}

#[test]
fn rungs_are_as_exact_as_the_body() {
    for off in [0.0, 0.001] {
        let rungs = ask(off, "ladder", "ladder_rungs");
        assert_eq!(rungs.len(), 2);
        assert!(rungs.iter().all(|rung| rung.exact == (off <= 0.0)));
        for rung in &rungs {
            let spacing = bounds(rung, "spacing");
            assert!(
                near(spacing, 0.28 - 2.0 * off, 0.28 + 2.0 * off),
                "{spacing:?}"
            );
        }
    }
}

#[test]
fn a_gap_is_as_exact_as_both_bodies() {
    for off in [0.0, 0.001] {
        let gaps = ask(off, "beam", "facing_gaps;to=wall;reach=0.1");
        let [gap] = &gaps[..] else { panic!("{gaps:?}") };
        assert_eq!(gap.exact, off <= 0.0);
        let widest = bounds(gap, "greatest");
        assert!(
            near(widest, 0.01 - 2.0 * off, 0.01 + 2.0 * off),
            "{widest:?}"
        );
    }
}
