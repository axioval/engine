//! `parallel_runs` (#601) over stated axes: rounding widens a lap, and a
//! member only possibly one of the others is undecided.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    AxisStretch, CapabilityRegistry, MeasuredMember, Measurement, MemberAxes, MemberAxis,
    MemberAxisError, MemberAxisService, MemberAxisServiceHandle, MemberValue, measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

/// Two bars along x lapping from 4.2 m to 5 m, 20 mm apart, their
/// coordinates off by as much as held; `post` has no axis.
struct Bars(f64);

impl MemberAxisService for Bars {
    fn member_axes(&self, object: &ObjectId) -> Result<MemberAxes, MemberAxisError> {
        let (from, to) = match object.local_id.as_str() {
            "a" => ([0.0, 0.0, 0.0], [5.0, 0.0, 0.0]),
            "b" => ([4.2, 0.02, 0.0], [9.0, 0.02, 0.0]),
            _ => {
                return Err(MemberAxisError::Unknown {
                    object: object.clone(),
                    why: "it has no body".into(),
                });
            }
        };
        let axis = MemberAxis {
            stretches: vec![AxisStretch { from, to, at: 0.0 }],
            radius: Some(0.008),
        };
        MemberAxes::try_new(
            object.clone(),
            vec![axis],
            self.0,
            Evidence::exact(source(), format!("axis:{object}")),
        )
    }
}

fn runs(off: f64) -> Vec<MeasuredMember> {
    let (project, mut services) = Model::default()
        .object("a", "bar")
        .object("b", "bar")
        .object("post", "bar")
        .services();
    services
        .register(MemberAxisServiceHandle::new(Arc::new(Bars(off))))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    measured_members(&services, &id("a"), "parallel_runs;with=bar;distance=0.1").unwrap()
}

fn length(member: &MeasuredMember, field: &str) -> (f64, f64) {
    match &member.fields[field] {
        MemberValue::Measured(measured) => match measured {
            Measurement::Value { lower, upper, .. }
            | Measurement::Rounded { lower, upper, .. }
            | Measurement::Cited { lower, upper, .. } => (*lower, *upper),
            other => panic!("{field}: {other:?}"),
        },
        other => panic!("{field}: {other:?}"),
    }
}

#[test]
fn a_lap_is_known_as_well_as_the_axes_are() {
    let found = runs(0.0);
    assert_eq!(found.len(), 2);
    for (field, expected) in [
        ("overlap", 0.8),
        ("axis_distance", 0.02),
        ("clear_distance", 0.004),
        ("from", 4.2),
        ("to", 5.0),
        ("axis", 1.0),
    ] {
        let (low, high) = length(&found[0], field);
        assert!(
            (low - expected).abs() < 1e-9 && (high - expected).abs() < 1e-9,
            "{field}: {low}..{high}"
        );
    }
    let (low, high) = length(&runs(0.001)[0], "overlap");
    assert!(low < 0.797 && high > 0.803, "{low}..{high}");
}

/// Without a body to tell it apart, a member of no known axis may lap any.
#[test]
fn a_member_without_a_known_axis_is_undecided() {
    let found = runs(0.0);
    assert!(found[0].certain && !found[1].certain);
    assert!(
        matches!(&found[1].fields["overlap"], MemberValue::Undecided { why } if why.contains("no body"))
    );
}
