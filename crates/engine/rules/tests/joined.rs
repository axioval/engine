//! `joined_outline`, `centroid`, `centre_distance` (#647, #652) and
//! `overhangs` (#651) over a
//! service that knows its bodies within a stated bound: what is exact and what
//! is not.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    BodyCentre, CapabilityRegistry, CentrePlacement, ElevationInterval, FootprintOutline,
    MeasuredMember, Measurement, MemberValue, ObjectBounds, PlanArea, PlanAreaError,
    PlanAreaService, PlanAreaServiceHandle, PlanCentre, PlanLength, PlanSpan, PlanSpanError,
    PlanSpanService, PlanSpanServiceHandle, PropertyResolution, ProximityError, ProximityEvidence,
    ProximityRequest, ProximityService, ProximityServiceHandle, ServiceRegistry, VerticalExtent,
    VerticalExtentError, VerticalExtentService, VerticalExtentServiceHandle, measured_members,
    measured_value,
};
use axioval_ir::{Evidence, ObjectId, Project, PropertyValue};
use common::{Model, id, source};

/// Blocks of 10 m, the one named by its number that many metres along x, each
/// known within the bound.
struct Row(f64);

impl Row {
    fn cited(&self) -> Evidence {
        let mut evidence = Evidence::exact(source(), "row");
        evidence.exact = self.0 <= 0.0;
        evidence
    }
}

fn starts(object: &ObjectId) -> f64 {
    object.local_id.parse().unwrap()
}

impl PlanAreaService for Row {
    fn measure_footprint(&self, _: &ObjectId) -> Result<PlanArea, PlanAreaError> {
        unreachable!("no area is asked for")
    }

    fn measure_plan_overlap(&self, _: &ObjectId, _: &ObjectId) -> Result<PlanArea, PlanAreaError> {
        unreachable!("no overlap is asked for")
    }

    /// The blocks asked for stand side by side.
    fn measure_footprint_outline(
        &self,
        objects: &[ObjectId],
    ) -> Result<FootprintOutline, PlanAreaError> {
        let from = objects.iter().map(starts).fold(f64::INFINITY, f64::min);
        let to = objects.iter().map(starts).fold(0.0, f64::max) + 10.0;
        let ring = vec![[from, 0.0], [to, 0.0], [to, 8.0], [from, 8.0]];
        FootprintOutline::try_new(objects.to_vec(), vec![ring], self.0, self.cited())
    }
}

impl VerticalExtentService for Row {
    fn measure_vertical_extent(
        &self,
        object: &ObjectId,
    ) -> Result<VerticalExtent, VerticalExtentError> {
        let known = |at: f64| ElevationInterval::try_new(at - self.0, at + self.0);
        VerticalExtent::try_new(object.clone(), known(0.0)?, known(3.0)?, self.cited())
    }
}

impl PlanSpanService for Row {
    fn measure_diameter(&self, _: &ObjectId) -> Result<PlanLength, PlanSpanError> {
        unreachable!("no diameter is asked for")
    }

    fn measure_span(
        &self,
        first: &ObjectId,
        second: &ObjectId,
        _: PlanSpan,
    ) -> Result<PlanLength, PlanSpanError> {
        let apart = (starts(first) - starts(second)).abs();
        PlanLength::try_new(apart - self.0, apart + self.0, self.cited())
    }

    fn measure_centre(&self, object: &ObjectId) -> Result<PlanCentre, PlanSpanError> {
        let point = [starts(object) + 5.0, 4.0];
        let placed = CentrePlacement::Inside;
        PlanCentre::try_new(object.clone(), point, self.0, placed, self.cited())
    }
}

impl ProximityService for Row {
    fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        unreachable!("no bounds are asked for")
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        unreachable!("no proximity is asked for")
    }

    fn measure_body_centre(&self, object: &ObjectId) -> Result<BodyCentre, ProximityError> {
        let point = [starts(object) + 5.0, 4.0, 1.5];
        BodyCentre::try_new(object.clone(), point, self.0, self.cited())
    }
}

fn site(off: f64) -> (Project, ServiceRegistry) {
    let (project, mut services) = Model::default()
        .object("0", "house")
        .object("10", "house")
        .object("30", "shed")
        .services();
    let row = Arc::new(Row(off));
    services
        .register(PlanAreaServiceHandle::new(row.clone()))
        .unwrap();
    services
        .register(VerticalExtentServiceHandle::new(row.clone()))
        .unwrap();
    services
        .register(PlanSpanServiceHandle::new(row.clone()))
        .unwrap();
    services.register(ProximityServiceHandle::new(row)).unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    (project, services)
}

fn together(off: f64, list: &str) -> MeasuredMember {
    let (_, services) = site(off);
    let mut found = measured_members(&services, &id("0"), list).unwrap();
    assert_eq!(found.len(), 1);
    found.remove(0)
}

/// The bounds a field is told within, and whether it is but rounded.
fn bounds(member: &MeasuredMember, field: &str) -> (f64, f64, bool) {
    let MemberValue::Measured(value) = &member.fields[field] else {
        panic!("{field}: {member:?}")
    };
    match value {
        Measurement::Rounded { lower, upper, .. } => (*lower, *upper, true),
        Measurement::Cited { lower, upper, .. } => (*lower, *upper, false),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_joined_outline_is_as_exact_as_what_it_joins() {
    for (off, exact) in [(0.0, true), (0.01, false)] {
        let row = together(off, "joined_outline;of=house");
        assert_eq!(row.exact, exact);
        for (field, value) in [("length", 20.0), ("width", 8.0), ("height", 3.0)] {
            let (low, high, rounded) = bounds(&row, field);
            assert_eq!(rounded, exact, "{field}");
            assert!(low <= value && value <= high && high - low < 0.2, "{field}");
        }
    }
    // Alone without anything named.
    let (low, high, _) = bounds(&together(0.0, "joined_outline"), "length");
    assert!((low - 10.0).abs() < 1e-9 && (high - 10.0).abs() < 1e-9);
}

/// The first house reaches 10 m out from the side of the next it stands at.
#[test]
fn an_overhang_is_as_exact_as_both_outlines() {
    for (off, exact) in [(0.0, true), (0.01, false)] {
        let side = together(off, "overhangs;over=house");
        assert_eq!(side.exact, exact);
        let (low, high, rounded) = bounds(&side, "greatest");
        assert_eq!(rounded, exact);
        assert!(
            (low - (10.0 - 2.0 * off)).abs() < 1e-9 && (high - (10.0 + 2.0 * off)).abs() < 1e-9
        );
        // No coordinate system states where north is.
        assert!(matches!(
            &side.fields["azimuth"],
            MemberValue::Undecided { .. }
        ));
    }
    let side = together(0.0, "overhangs;over=house;reference=project_north");
    let (west, ..) = bounds(&side, "azimuth");
    assert!((west - 270.0_f64.to_radians()).abs() < 1e-9);
}

/// The numbers `name` may have at the first house, and whether its evidence
/// is exact.
fn told(off: f64, name: &str) -> (f64, f64, bool) {
    let (project, services) = site(off);
    let read = measured_value(&services, &project, &id("0"), name).unwrap();
    let PropertyResolution::Present(resolved) = read else {
        panic!("{name} is absent")
    };
    let property = resolved.property();
    let point = |value: &PropertyValue| match value {
        PropertyValue::Quantity { value, .. } => *value,
        other => panic!("{other:?}"),
    };
    let (low, high) = match &property.value {
        PropertyValue::Bounded {
            lower: Some(lower),
            upper: Some(upper),
            ..
        } => (point(lower), point(upper)),
        PropertyValue::Measured { lower, upper, .. } => (*lower, *upper),
        value => (point(value), point(value)),
    };
    (low, high, property.evidence.as_ref().unwrap().exact)
}

fn near(off: f64, name: &str, value: f64) {
    let (low, high, exact) = told(off, name);
    assert_eq!(exact, off <= 0.0, "{name}");
    assert!((low - (value - off)).abs() < 1e-9, "{name}: {low}");
    assert!((high - (value + off)).abs() < 1e-9, "{name}: {high}");
}

#[test]
fn a_centre_is_as_exact_as_measured() {
    for off in [0.0, 0.01] {
        near(off, "centroid;axis=x", 5.0);
        near(off, "centroid;axis=y;of=body", 4.0);
        near(off, "centroid;axis=z;of=body", 1.5);
    }
}

#[test]
fn the_distance_between_centres_is_as_exact_as_measured() {
    for off in [0.0, 0.01] {
        near(off, "centre_distance;to=house,shed", 10.0);
        near(off, "centre_distance;to=house,shed;mode=farthest", 30.0);
    }
}
