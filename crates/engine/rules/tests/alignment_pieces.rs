//! `alignment_pieces` and `sight_distances` (#635) over a service that answers
//! as told: where the pieces are cut, what each states, and what a law or a
//! sight the service refuses leaves open.
#![allow(missing_docs)]

mod common;

use std::sync::{Arc, Mutex};

use axioval_engine::{
    AlignmentBody, AlignmentBodyRequest, AlignmentCrossing, AlignmentError, AlignmentGap,
    AlignmentInterval, AlignmentPair, AlignmentPairRequest, AlignmentParameter, AlignmentPosition,
    AlignmentProfile, AlignmentProfileRequest, AlignmentRequest, AlignmentService,
    AlignmentServiceHandle, AlongExtremes, BodyStretch, CapabilityRegistry, MeasuredMember,
    Measurement, MemberValue, ProfilePiece, SightDistance, SightDistanceRequest, SightField,
    SightFieldBody, SightFieldRequest, SightFieldView, measured_members,
};
use axioval_ir::Evidence;
use common::{Model, id, source};

/// A road 200 m long, stationed from 1000 to 1100 and then from 2000: its
/// gradient falls evenly from 4 % to -4 %, its curvature begins at 50 m, a
/// rounding off where the plan states it, it has no cant, and its vertical
/// curvature is refused.
#[derive(Default)]
struct Road {
    exact: bool,
    sights: Mutex<Vec<(f64, f64)>>,
}

fn point(value: f64) -> AlignmentInterval {
    AlignmentInterval::exact(value).unwrap()
}

fn evidence(exact: bool, locator: &str) -> Evidence {
    let mut evidence = Evidence::exact(source(), locator);
    evidence.exact = exact;
    evidence
}

impl AlignmentService for Road {
    fn measure_alignment_position(
        &self,
        request: &AlignmentRequest,
    ) -> Result<AlignmentPosition, AlignmentError> {
        Err(AlignmentError::UnknownObject(request.object().clone()))
    }

    /// The other crosses at 1050, square and 5 m above, and may touch at 2010.
    fn measure_alignment_pair(
        &self,
        request: &AlignmentPairRequest,
    ) -> Result<AlignmentPair, AlignmentError> {
        let crossing = |station: f64, certain| AlignmentCrossing {
            certain,
            station: (station, station),
            other_station: (20.0, 20.0),
            angle: (1.5, std::f64::consts::FRAC_PI_2),
            height: (5.0, 5.0),
            at: [0.0, 0.0],
            within: 0.0,
        };
        let gap = |distance: f64| AlignmentGap {
            distance: (distance, distance + 1.0e-4),
            station: (1000.0, 1000.0),
        };
        Ok(AlignmentPair {
            request: request.clone(),
            crossings: vec![crossing(1050.0, true), crossing(2010.0, false)],
            least: gap(0.0),
            greatest: gap(30.0),
            evidence: evidence(self.exact, "pair"),
        })
    }

    /// Every body named stands in the one field, the last perhaps.
    fn measure_sight_field(
        &self,
        request: &SightFieldRequest,
    ) -> Result<SightField, AlignmentError> {
        let last = request.bodies.last().cloned();
        let off = if self.exact { 0.0 } else { 0.01 };
        Ok(SightField {
            request: request.clone(),
            views: vec![SightFieldView {
                certain: true,
                crossing: (1050.0, 1050.0),
                eye: (1050.0 - request.back, 1050.0 - request.back),
                bodies: request
                    .bodies
                    .iter()
                    .map(|body| SightFieldBody {
                        object: body.clone(),
                        certain: Some(body) != last.as_ref(),
                        above: (0.7 - off, 0.7 + off),
                    })
                    .collect(),
            }],
            evidence: evidence(self.exact, "field"),
        })
    }

    /// From 1010 on the beam is 3 m wide, and 2.5 m at 1040.
    fn measure_alignment_body(
        &self,
        request: &AlignmentBodyRequest,
    ) -> Result<AlignmentBody, AlignmentError> {
        let off = if self.exact { 0.0 } else { 0.01 };
        let about = |value: f64| (value - off, value + off);
        let value = |least: f64, greatest: f64| AlongExtremes {
            least: about(least),
            least_station: (1040.0, 1040.0),
            greatest: about(greatest),
            greatest_station: (1010.0, 1010.0),
        };
        Ok(AlignmentBody {
            request: request.clone(),
            stretches: vec![BodyStretch {
                start: (1010.0, 1010.0),
                end: (1090.0, 1090.0),
                width: value(2.5, 3.0),
                height: value(1.0, 1.0),
                area: value(2.5, 3.0),
                underside: value(-1.0, 5.0),
            }],
            evidence: evidence(self.exact, "along"),
        })
    }

    fn measure_alignment_profile(
        &self,
        request: &AlignmentProfileRequest,
    ) -> Result<AlignmentProfile, AlignmentError> {
        let slack = if self.exact { 0.0 } else { 1.0e-9 };
        let around = |value: f64| AlignmentInterval::try_new(value - slack, value + slack).unwrap();
        let piece = |from: f64, to: f64, station: f64, start: f64, end: f64| {
            ProfilePiece::try_new(
                AlignmentInterval::try_new(from, to).unwrap(),
                station,
                around(start),
                around(end),
                around((end - start) / (to - from)),
            )
            .unwrap()
        };
        let pieces = match request.parameter() {
            AlignmentParameter::Gradient => vec![
                piece(0.0, 100.0, 1000.0, 0.04, 0.0),
                piece(100.0, 200.0, 2000.0, 0.0, -0.04),
            ],
            AlignmentParameter::Curvature => vec![
                piece(0.0, 50.0, 1000.0, 0.0, 0.0),
                piece(50.0, 100.0 + 1.0e-9, 1050.0, 0.01, 0.01),
                piece(100.0 + 1.0e-9, 200.0, 2000.0, 0.01, 0.01),
            ],
            AlignmentParameter::Height => vec![
                piece(0.0, 100.0, 1000.0, 10.0, 12.0),
                piece(100.0, 200.0, 2000.0, 12.0, 10.0),
            ],
            AlignmentParameter::VerticalCurvature => {
                return Err(AlignmentError::Unavailable("a vertical clothoid".into()));
            }
            AlignmentParameter::Cant | AlignmentParameter::CantRatio => {
                return AlignmentProfile::try_new(request.clone(), None, evidence(true, "none"));
            }
        };
        AlignmentProfile::try_new(
            request.clone(),
            Some(pieces),
            evidence(self.exact, "profile"),
        )
    }

    fn sights_over_stretches(&self) -> bool {
        true
    }

    /// 90 m from every place, but none from the second kilometre.
    fn measure_sight_distance(
        &self,
        request: &SightDistanceRequest,
    ) -> Result<SightDistance, AlignmentError> {
        self.sights
            .lock()
            .unwrap()
            .push((request.station(), request.stretch()));
        if request.station() >= 2000.0 {
            return Err(AlignmentError::Unavailable("a post is unmeasured".into()));
        }
        SightDistance::try_new(
            request.clone(),
            point(request.range()),
            Vec::new(),
            evidence(self.exact, "sight"),
        )
    }
}

fn ask(exact: bool, list: &str) -> (Vec<MeasuredMember>, Arc<Road>) {
    let (project, mut services) = Model::default()
        .object("axis", "alignment")
        .object("track", "railway")
        .object("car", "beam")
        .object("sign", "post")
        .services();
    let road = Arc::new(Road {
        exact,
        ..Road::default()
    });
    services
        .register(AlignmentServiceHandle::new(road.clone()))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let found = measured_members(&services, &id("axis"), list).unwrap();
    (found, road)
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

fn near(found: (f64, f64), (low, high): (f64, f64)) {
    assert!(
        (found.0 - low).abs() < 1.0e-6 && (found.1 - high).abs() < 1.0e-6,
        "{found:?} is not {low} to {high}"
    );
}

/// Cut where the plan and the gradient change and at the station equation, a
/// rounding between two laws making no piece of its own.
#[test]
fn pieces_are_cut_where_a_law_changes_and_as_exact_as_the_laws() {
    for exact in [true, false] {
        let (found, _) = ask(exact, "alignment_pieces");
        assert_eq!(found.len(), 3);
        for (piece, (from, to)) in
            found
                .iter()
                .zip([(1000.0, 1050.0), (1050.0, 1100.0), (2000.0, 2100.0)])
        {
            assert_eq!(piece.exact, exact);
            near(bounds(piece, "from"), (from, from));
            near(bounds(piece, "to"), (to, to));
        }
        // Over the piece every value, at its ends the law's own.
        near(bounds(&found[1], "gradient"), (0.0, 0.02));
        near(bounds(&found[1], "gradient_start"), (0.02, 0.02));
        near(bounds(&found[1], "gradient_end"), (0.0, 0.0));
        near(bounds(&found[0], "curvature_end"), (0.0, 0.0));
        near(bounds(&found[1], "curvature"), (0.01, 0.01));
        near(bounds(&found[2], "height"), (10.0, 12.0));
        // The hull of what changes over a piece is a bound, never rounding.
        assert!(matches!(
            &found[1].fields["gradient"],
            MemberValue::Measured(Measurement::Cited { exact: cited, .. }) if *cited == exact
        ));
        // No cant is a statement, a law that cannot be bounded none.
        assert!(matches!(
            &found[0].fields["cant"],
            MemberValue::Measured(Measurement::Absent { .. })
        ));
        assert!(matches!(
            &found[0].fields["vertical_curvature"],
            MemberValue::Undecided { why } if why.contains("vertical clothoid")
        ));
    }
    let (found, _) = ask(true, "alignment_pieces;step=20");
    assert_eq!(found.len(), 3 + 3 + 5);
}

#[test]
fn every_place_of_the_road_is_looked_from_and_a_refused_sight_stays_open() {
    for exact in [true, false] {
        let (found, road) = ask(
            exact,
            "sight_distances;every=60;eye_height=1;target_height=0.5;range=90",
        );
        // Neither a change of the gradient nor of the plan cuts it, the
        // station equation does.
        assert_eq!(
            *road.sights.lock().unwrap(),
            [
                (1000.0, 50.0),
                (1050.0, 50.0),
                (2000.0, 50.0),
                (2050.0, 50.0)
            ]
        );
        assert_eq!(found.len(), 4);
        assert_eq!(found[0].exact, exact);
        near(bounds(&found[0], "distance"), (90.0, 90.0));
        near(bounds(&found[1], "ahead"), (100.0, 100.0));
        assert!(matches!(
            &found[2].fields["distance"],
            MemberValue::Undecided { why } if why.contains("unmeasured")
        ));
    }
}

#[test]
fn two_alignments_are_as_exact_as_compared() {
    for exact in [true, false] {
        let (crossings, _) = ask(exact, "alignment_crossings;with=railway,alignment");
        let sure: Vec<bool> = crossings.iter().map(|crossing| crossing.certain).collect();
        assert_eq!(sure, [true, false]);
        assert!(crossings.iter().all(|crossing| crossing.exact == exact));
        assert_eq!(bounds(&crossings[0], "station"), (1050.0, 1050.0));
        assert_eq!(bounds(&crossings[0], "height"), (5.0, 5.0));
        let (spacing, _) = ask(exact, "alignment_spacing;with=railway");
        assert_eq!(spacing.len(), 1);
        assert_eq!(spacing[0].exact, exact);
        assert_eq!(bounds(&spacing[0], "greatest"), (30.0, 30.0 + 1.0e-4));
    }
}

#[test]
fn a_body_is_followed_as_exactly_as_it_is_drawn() {
    for exact in [true, false] {
        let (stretches, _) = ask(exact, "sections_along;alignment=railway");
        let [stretch] = &stretches[..] else {
            panic!("{stretches:?}")
        };
        assert_eq!(stretch.exact, exact);
        let (low, high) = bounds(stretch, "least_width");
        assert!(low <= 2.5 && 2.5 <= high && (high > low) != exact);
        assert_eq!(bounds(stretch, "least_width_station"), (1040.0, 1040.0));
        assert!(bounds(stretch, "least_underside").0 <= -1.0);
    }
}

#[test]
fn a_sight_field_is_as_exact_as_the_bodies_in_it() {
    for exact in [true, false] {
        let list =
            "sight_field_bodies;with=railway;bodies=beam,post;back=10;reach=30;low=0.8;high=2.5";
        let (found, _) = ask(exact, list);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().all(|body| body.exact == exact));
        assert_eq!([found[0].certain, found[1].certain], [true, false]);
        assert_eq!(bounds(&found[0], "eye_station"), (1040.0, 1040.0));
        let (low, high) = bounds(&found[0], "above");
        assert!(low <= 0.7 && 0.7 <= high && (high > low) != exact);
    }
}
