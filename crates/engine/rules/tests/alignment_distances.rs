//! `alignment_distances` (#624) over a service that answers as told: which
//! alignment is asked along, and how each distance reads.
#![allow(missing_docs)]

mod common;

use std::sync::Arc;

use axioval_engine::{
    AlignmentError, AlignmentInterval, AlignmentPosition, AlignmentRequest, AlignmentService,
    AlignmentServiceHandle, AlignmentSpan, CapabilityRegistry, MeasuredMember, Measurement,
    MemberValue, PropertyResolutionError, measured_members,
};
use axioval_ir::Evidence;
use common::{Model, id, source};

/// Bodies along `axis`, each within a centimetre, whose station labels jump
/// by 1000 between them.
struct Road;

impl AlignmentService for Road {
    fn measure_alignment_position(
        &self,
        request: &AlignmentRequest,
    ) -> Result<AlignmentPosition, AlignmentError> {
        Err(AlignmentError::UnknownObject(request.object().clone()))
    }

    fn measure_alignment_span(
        &self,
        request: &AlignmentRequest,
    ) -> Result<AlignmentSpan, AlignmentError> {
        let (from, to) = match request.object().local_id.as_str() {
            "vehicle" => (100.0, 108.0),
            "ahead" => (183.0, 213.0),
            "behind" => (20.0, 50.0),
            _ => return Err(AlignmentError::OffRange("it reaches beyond the end".into())),
        };
        let around = |at: f64| AlignmentInterval::try_new(at - 0.01, at + 0.01).unwrap();
        let label = |at: f64| around(if at > 150.0 { at + 1000.0 } else { at });
        let mut evidence = Evidence::exact(source(), "span");
        evidence.exact = false;
        AlignmentSpan::try_new(
            request.clone(),
            [around(from), around(to)],
            [label(from), label(to)],
            evidence,
        )
    }
}

fn asked(alignments: &[&str]) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
    let mut model = Model::default().object("vehicle", "vehicle");
    for area in ["ahead", "behind", "off"] {
        model = model.object(area, "area");
    }
    for alignment in alignments {
        model = model.object(alignment, "alignment");
    }
    let (project, mut services) = model.services();
    services
        .register(AlignmentServiceHandle::new(Arc::new(Road)))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    measured_members(
        &services,
        &id("vehicle"),
        "alignment_distances;alignment=alignment;to=area",
    )
}

#[test]
fn distances_are_signed_and_as_inexact_as_the_bodies() {
    let found = asked(&["axis"]).unwrap();
    assert!(found.iter().all(|member| member.certain && !member.exact));
    let [ahead, behind, off] = &found[..] else {
        panic!("{found:?}")
    };
    // Along the road, whatever its stations are labelled.
    for (member, expected) in [(ahead, 75.0), (behind, -50.0)] {
        let MemberValue::Measured(Measurement::Cited {
            lower,
            upper,
            exact: false,
            ..
        }) = &member.fields["distance"]
        else {
            panic!("{member:?}")
        };
        assert!(
            *lower <= expected - 0.02 && *upper >= expected + 0.02 && upper - lower < 0.041,
            "[{lower}, {upper}] must hold {expected}"
        );
    }
    // One that cannot be placed is listed, its distance open.
    for field in ["distance", "beside"] {
        let MemberValue::Undecided { why } = &off.fields[field] else {
            panic!("{off:?}")
        };
        assert!(why.contains("beyond the end"), "{why}");
    }
}

#[test]
fn without_one_alignment_nothing_is_measured() {
    for (alignments, said) in [
        (&[][..], "no alignment"),
        (&["axis", "other"], "2 alignments"),
    ] {
        let error = asked(alignments).unwrap_err().to_string();
        assert!(error.contains(said), "{error}");
    }
}
