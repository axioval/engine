//! `grid_distance`, `grid_axes` and `grid_crossings` (#591) of an object whose
//! centre is known only within a bound, as a tessellated footprint's is.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    CapabilityRegistry, CentrePlacement, GridAxis, GridCurve, GridError, MeasuredMember,
    Measurement, MemberValue, PlanCentre, PlanLength, PlanSpan, PlanSpanError, PlanSpanService,
    PlanSpanServiceHandle, SourceSnapshot, StructuralGrid, StructuralGridService,
    StructuralGridServiceHandle, measured_members,
};
use axioval_ir::{Evidence, ObjectId, SourceId};
use common::{Model, id, source};

/// Centres 1 m east and 0.1 m north of the crossing A/1, known within the
/// radius held.
struct Centres(f64);

impl PlanSpanService for Centres {
    fn measure_diameter(&self, _: &ObjectId) -> Result<PlanLength, PlanSpanError> {
        Err(PlanSpanError::Unavailable("unused".into()))
    }

    fn measure_span(
        &self,
        _: &ObjectId,
        _: &ObjectId,
        _: PlanSpan,
    ) -> Result<PlanLength, PlanSpanError> {
        Err(PlanSpanError::Unavailable("unused".into()))
    }

    fn measure_centre(&self, object: &ObjectId) -> Result<PlanCentre, PlanSpanError> {
        let mut evidence = Evidence::exact(source(), "centre");
        evidence.exact = self.0 == 0.0;
        PlanCentre::try_new(
            object.clone(),
            [1.0, 0.1],
            self.0,
            CentrePlacement::Inside,
            evidence,
        )
    }
}

struct Grids(Vec<SourceSnapshot>);

impl StructuralGridService for Grids {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.0
    }

    fn grids(&self, source: &SourceId) -> Result<Vec<StructuralGrid>, GridError> {
        let along = |tag: &str, family, to| GridAxis {
            locator: format!("#{tag}"),
            tag: Some(tag.into()),
            family,
            curve: GridCurve::Straight {
                from: [0.0, 0.0],
                to,
                endless: true,
            },
        };
        let axes = vec![along("A", 0, [1.0, 0.0]), along("1", 1, [0.0, 1.0])];
        let evidence = Evidence::exact(source.clone(), "grid:G");
        StructuralGrid::try_new(source.clone(), None, axes, evidence).map(|grid| vec![grid])
    }
}

fn services(radius: f64) -> (axioval_engine::ServiceRegistry, axioval_ir::Project) {
    let (project, mut services) = Model::default().object("column", "column").services();
    services
        .register(StructuralGridServiceHandle::new(Arc::new(Grids(vec![
            SourceSnapshot::try_new(source(), "r1", "sha256:1").unwrap(),
        ]))))
        .unwrap();
    services
        .register(PlanSpanServiceHandle::new(Arc::new(Centres(radius))))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    (services, project)
}

fn distance(radius: f64, name: &str) -> ((f64, f64), bool) {
    let (services, project) = services(radius);
    common::measured_cited(&services, &project, &id("column"), name)
        .unwrap()
        .unwrap()
}

fn near((lower, upper): (f64, f64), expected: (f64, f64)) -> bool {
    (lower - expected.0).abs() < 1e-12 && (upper - expected.1).abs() < 1e-12
}

/// A centre known within 0.05 m moves the distance by as much, and is never
/// exact; it never lies nearer than nothing.
#[test]
fn a_distance_from_an_approximate_centre_is_inexact() {
    let (sure, exact) = distance(0.0, "grid_distance");
    assert!(near(sure, (0.1, 0.1)) && exact, "{sure:?}");
    let (found, exact) = distance(0.05, "grid_distance");
    assert!(near(found, (0.05, 0.15)) && !exact, "{found:?}");
    let (found, _) = distance(0.2, "grid_distance");
    assert!(near(found, (0.0, 0.3)), "{found:?}");
    let apart = 1.0_f64.hypot(0.1);
    let (found, exact) = distance(0.05, "grid_distance;to=crossing");
    assert!(
        near(found, (apart - 0.05, apart + 0.05)) && !exact,
        "{found:?}"
    );
}

#[test]
fn a_list_names_its_axes_and_leaves_an_unknown_angle_open() {
    let (services, _) = services(0.0);
    let axes: Vec<MeasuredMember> =
        measured_members(&services, &id("column"), "grid_axes").unwrap();
    assert_eq!(axes.len(), 2);
    assert!(matches!(&axes[0].fields["axis"], MemberValue::Text { text } if text == "A"));
    assert!(matches!(&axes[1].fields["family"], MemberValue::Text { text } if text == "v"));
    assert!(matches!(
        &axes[0].fields["grid"],
        MemberValue::Measured(Measurement::Absent { .. })
    ));
    // This service orients no footprint, so no angle is told.
    assert!(matches!(
        &axes[0].fields["angle"],
        MemberValue::Undecided { .. }
    ));
    let crossings = measured_members(&services, &id("column"), "grid_crossings").unwrap();
    assert_eq!(crossings.len(), 1);
    assert!(
        matches!(&crossings[0].fields["crossing"], MemberValue::Text { text } if text == "A/1")
    );
}
