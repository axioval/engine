//! `stair-geometry` and `ramp-geometry` over measured flights and ramps.
#![allow(missing_docs)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use axioval_engine::{
    Arrival, CapabilityEvaluation, ClearanceBelow, ClearanceBelowRequest, ClearanceOutcome,
    ClearanceRequest, ClearanceShape, CompleteClearanceEvidence, ElevationInterval,
    FreeAreaEvidence, FreeAreaRequest, FreeSpaceError, FreeSpaceService, FreeSpaceServiceHandle,
    GeometryFidelity, HandrailEvidence, HandrailRequest, Headroom, HeadroomRequest, Landing,
    LandingEvidence, LandingExtent, LandingRequest, MeasuredInterval, MetricDirection,
    ObjectBounds, ObstructionEvidence, PlacementOutcome, PlacementRequest, PlanSegment,
    ProjectedDistanceEvidence, ProximityError, ProximityEvidence, ProximityProjection,
    ProximityRequest, ProximityService, ProximityServiceHandle, RailMeasurement, RiserClosure,
    SlopedRun, SlopedSurface, StretchPart, Tread, TreadFlight, TreadFlightRequest, WalkingEnd,
    WalkingLine, WalkingLinePlacement, WalkingStretch, WalkingSurfaceError, WalkingSurfaceService,
    WalkingSurfaceServiceHandle,
};
use axioval_engine::{
    ClearWidthEvidence, ClearWidthRequest, LandingClearWidth, LandingClearWidthEvidence,
    LandingClearWidthRequest, PlanArea, PlanAreaError, PlanAreaService, PlanAreaServiceHandle,
    PlanLength, PlanRectangle, PlanSpan, PlanSpanError, PlanSpanService, PlanSpanServiceHandle,
    RectangleOrientation, VerticalExtent, VerticalExtentError, VerticalExtentService,
    VerticalExtentServiceHandle,
};
use axioval_ir::contract::{ComparisonOperator, ParameterValue, Selector, TableRow};
use axioval_ir::{Evidence, NotEvaluatedReason, ObjectId, PropertyValue};
use axioval_rules::{RampGeometryCheck, StairGeometryCheck};
use common::{
    Model, assert_deviation, boolean, deviation_of, findings, id, kind, number, rule, selector,
    source, string, unevaluated,
};

fn metres(value: f64) -> ParameterValue {
    ParameterValue::Quantity {
        value,
        unit: "m".into(),
    }
}

fn point(value: f64) -> ElevationInterval {
    ElevationInterval::exact(value).unwrap()
}

fn around(value: f64, margin: f64) -> ElevationInterval {
    ElevationInterval::try_new(value - margin, value + margin).unwrap()
}

fn x() -> MetricDirection {
    MetricDirection::try_new([1.0, 0.0, 0.0]).unwrap()
}

/// The parts of a flight a request is answered with.
#[derive(Clone)]
struct Parts {
    line: WalkingLine,
    base: ElevationInterval,
    top: ElevationInterval,
    treads: Vec<Tread>,
    /// The treads measured along a line from the inner side, if different.
    inner: Option<Vec<Tread>>,
    evidence: Evidence,
    arrival: Arrival,
}

impl Parts {
    fn answer(&self, request: &TreadFlightRequest) -> Result<TreadFlight, WalkingSurfaceError> {
        let treads = match (request.walking_line(), &self.inner) {
            (WalkingLinePlacement::FromInnerSide(_), Some(inner)) => inner.clone(),
            _ => self.treads.clone(),
        };
        TreadFlight::try_new(
            request.clone(),
            self.line.clone(),
            self.base,
            self.top,
            treads,
            self.evidence.clone(),
        )?
        .with_arrival(self.arrival.clone())
    }
}

impl From<TreadFlight> for Parts {
    fn from(flight: TreadFlight) -> Self {
        Self {
            line: flight.walking_line().clone(),
            base: flight.base(),
            top: flight.top(),
            treads: flight.treads().to_vec(),
            inner: None,
            evidence: flight.evidence().clone(),
            arrival: flight.arrival().clone(),
        }
    }
}

/// The flight of `object`, its walking line on its centre line.
fn straight(object: &str) -> TreadFlightRequest {
    TreadFlightRequest::new(id(object))
}

/// A flight on the floor with the given risers and 0.28 m goings, 1.2 m
/// wide, the last tread its top. With `margin`, every position is widened by
/// it.
fn flight(object: &str, risers: &[f64], margin: f64) -> TreadFlight {
    wide_flight(object, risers, margin, 1.2)
}

fn wide_flight(object: &str, risers: &[f64], margin: f64, width: f64) -> TreadFlight {
    let mut elevation = 0.0;
    let mut treads = Vec::new();
    for (step, riser) in risers.iter().enumerate() {
        elevation += riser;
        #[allow(clippy::cast_precision_loss)]
        let front = 0.28 * step as f64;
        let position = |value: f64| {
            if margin > 0.0 {
                around(value, margin)
            } else {
                point(value)
            }
        };
        treads.push(
            Tread::try_new(position(elevation), position(front), position(front + 0.28))
                .unwrap()
                .with_sides(point(0.0), point(width))
                .unwrap(),
        );
    }
    let evidence = Evidence {
        source: source(),
        locator: format!("tread-flight:{object}"),
        exact: margin == 0.0,
        witness: None,
        place: None,
    };
    let top = treads.last().unwrap().elevation();
    TreadFlight::try_new(
        straight(object),
        WalkingLine::Straight(x()),
        point(0.0),
        top,
        treads,
        evidence,
    )
    .unwrap()
}

fn ramp(object: &str, runs: &[(f64, f64)]) -> SlopedSurface {
    let mut start = 0.0;
    let mut bottom = 0.0;
    let runs = runs
        .iter()
        .map(|(rise, length)| {
            let run = SlopedRun::try_new(
                x(),
                point(bottom),
                point(bottom + rise),
                point(start),
                point(start + length),
            )
            .unwrap()
            .with_sides(point(0.0), point(1.5))
            .unwrap();
            start += length + 1.5;
            bottom += rise;
            run
        })
        .collect();
    let evidence = Evidence::exact(source(), format!("sloped-runs:{object}"));
    SlopedSurface::try_new(id(object), runs, evidence).unwrap()
}

/// A landing's carrier and, when measured, its depth and width.
type StatedLanding = (ObjectId, Option<(f64, f64)>);

/// Flights, ramps and headroom per object; anything else is unsupported.
#[derive(Default)]
struct Stairs {
    flights: BTreeMap<ObjectId, Parts>,
    ramps: BTreeMap<ObjectId, SlopedSurface>,
    /// Clearance per subject and obstacle.
    above: BTreeMap<(ObjectId, ObjectId), f64>,
    /// The landing per subject and end: its carrier and, when measured, its
    /// depth and width.
    landings: BTreeMap<(ObjectId, WalkingEnd), StatedLanding>,
    /// Clearance below per subject and space.
    below: BTreeMap<(ObjectId, ObjectId), f64>,
    /// Rails per subject and stretch.
    rails: BTreeMap<(ObjectId, WalkingStretch), Vec<(ObjectId, RailMeasurement)>>,
    /// A turning flight's straight parts, per subject; a turning flight
    /// without them has its landings and handrails refused.
    turning: BTreeMap<ObjectId, Vec<StretchPart>>,
    /// The leaving direction and arrival line per subject and end, where
    /// not along x from 0.
    ends: BTreeMap<(ObjectId, WalkingEnd), (MetricDirection, f64)>,
}

impl Stairs {
    fn flight(mut self, flight: TreadFlight) -> Self {
        self.flights
            .insert(flight.object().clone(), Parts::from(flight));
        self
    }

    fn parts(mut self, object: &str, parts: Parts) -> Self {
        self.flights.insert(id(object), parts);
        self
    }

    fn ramp(mut self, ramp: SlopedSurface) -> Self {
        self.ramps.insert(ramp.object().clone(), ramp);
        self
    }

    fn above(mut self, subject: &str, obstacle: &str, clearance: f64) -> Self {
        self.above.insert((id(subject), id(obstacle)), clearance);
        self
    }

    fn landing(
        mut self,
        subject: &str,
        end: WalkingEnd,
        carrier: &str,
        size: Option<(f64, f64)>,
    ) -> Self {
        self.landings
            .insert((id(subject), end), (id(carrier), size));
        self
    }

    fn end(
        mut self,
        subject: &str,
        end: WalkingEnd,
        direction: MetricDirection,
        edge: f64,
    ) -> Self {
        self.ends.insert((id(subject), end), (direction, edge));
        self
    }

    fn below(mut self, subject: &str, space: &str, clearance: f64) -> Self {
        self.below.insert((id(subject), id(space)), clearance);
        self
    }

    fn rail(
        mut self,
        subject: &str,
        stretch: WalkingStretch,
        rail: &str,
        measurement: RailMeasurement,
    ) -> Self {
        self.rails
            .entry((id(subject), stretch))
            .or_default()
            .push((id(rail), measurement));
        self
    }
}

impl Stairs {
    /// Measures a turning flight's landings and handrails in `parts`.
    fn in_parts(mut self, object: &str, parts: Vec<StretchPart>) -> Self {
        self.turning.insert(id(object), parts);
        self
    }

    /// Refuses `what` of a turning flight whose parts are not stated.
    fn straight(&self, subject: &ObjectId, what: &str) -> Result<(), WalkingSurfaceError> {
        match self.flights.get(subject) {
            Some(parts) if parts.line.is_turning() && !self.turning.contains_key(subject) => {
                Err(WalkingSurfaceError::Unsupported(format!(
                    "{subject} is a turning flight; its {what} are not measured"
                )))
            }
            _ => Ok(()),
        }
    }
}

impl WalkingSurfaceService for Stairs {
    fn measure_tread_flight(
        &self,
        request: &TreadFlightRequest,
    ) -> Result<TreadFlight, WalkingSurfaceError> {
        self.flights
            .get(request.object())
            .ok_or_else(|| WalkingSurfaceError::Unsupported("several pieces".into()))?
            .answer(request)
    }

    fn measure_sloped_runs(&self, object: &ObjectId) -> Result<SlopedSurface, WalkingSurfaceError> {
        self.ramps
            .get(object)
            .cloned()
            .ok_or_else(|| WalkingSurfaceError::Unavailable("not meshed".into()))
    }

    fn measure_headroom(&self, request: &HeadroomRequest) -> Result<Headroom, WalkingSurfaceError> {
        let mut least: Option<(f64, ObjectId)> = None;
        for obstacle in request.obstacles() {
            if let Some(clearance) = self
                .above
                .get(&(request.subject().clone(), obstacle.clone()))
                && least.as_ref().is_none_or(|(most, _)| clearance < most)
            {
                least = Some((*clearance, obstacle.clone()));
            }
        }
        let evidence = Evidence {
            source: source(),
            locator: format!("headroom:{}", request.subject().local_id),
            exact: false,
            witness: None,
            place: None,
        };
        match least {
            None => Headroom::try_new(request.clone(), None, vec![], evidence),
            Some((clearance, obstacle)) => Headroom::try_new(
                request.clone(),
                MeasuredInterval::try_new(clearance - 1e-9, clearance + 1e-9).ok(),
                vec![obstacle],
                evidence,
            ),
        }
    }

    /// Landings stated per end, found only when their carrier is requested;
    /// every one runs along x from an edge at 0. A turning flight's are
    /// refused, as the contract allows.
    fn measure_landing(
        &self,
        request: &LandingRequest,
    ) -> Result<LandingEvidence, WalkingSurfaceError> {
        self.straight(request.subject(), "landings")?;
        let landing = self
            .landings
            .get(&(request.subject().clone(), request.end()))
            .filter(|(carrier, _)| {
                carrier == request.subject() || request.candidates().contains(carrier)
            })
            .map(|(carrier, size)| {
                let extent = size.map(|(depth, width)| {
                    LandingExtent::try_new(point(depth), point(0.0), point(width)).unwrap()
                });
                Landing::new(carrier.clone(), extent)
            });
        let evidence = Evidence::exact(source(), format!("landing:{}", request.subject().local_id));
        let (direction, edge) = self
            .ends
            .get(&(request.subject().clone(), request.end()))
            .copied()
            .unwrap_or((x(), 0.0));
        LandingEvidence::try_new(request.clone(), direction, point(edge), landing, evidence)
    }

    fn measure_clearance_below(
        &self,
        request: &ClearanceBelowRequest,
    ) -> Result<ClearanceBelow, WalkingSurfaceError> {
        let mut least: Option<(f64, ObjectId)> = None;
        for space in request.spaces() {
            if let Some(clearance) = self.below.get(&(request.subject().clone(), space.clone()))
                && least.as_ref().is_none_or(|(most, _)| clearance < most)
            {
                least = Some((*clearance, space.clone()));
            }
        }
        let evidence = Evidence {
            source: source(),
            locator: format!("clearance-below:{}", request.subject().local_id),
            exact: false,
            witness: None,
            place: None,
        };
        match least {
            None => ClearanceBelow::try_new(request.clone(), None, vec![], evidence),
            Some((clearance, space)) => ClearanceBelow::try_new(
                request.clone(),
                MeasuredInterval::try_new(clearance - 1e-9, clearance + 1e-9).ok(),
                vec![space],
                evidence,
            ),
        }
    }

    /// Rails stated per stretch, found only when requested. A flight's pitch
    /// line runs from 0 to 0.84 m along x, a run's between its ends.
    fn measure_handrails(
        &self,
        request: &HandrailRequest,
    ) -> Result<HandrailEvidence, WalkingSurfaceError> {
        let subject = request.subject();
        let (pitch, sides) = match request.stretch() {
            WalkingStretch::Flight => {
                self.straight(subject, "handrails")?;
                let flight =
                    self.measure_tread_flight(&TreadFlightRequest::new(subject.clone()))?;
                let sides = flight.treads()[0].sides().unwrap();
                ((point(0.0), point(0.84)), sides)
            }
            WalkingStretch::Run(index) => {
                let ramp = self.measure_sloped_runs(subject)?;
                let run = ramp.runs()[index];
                ((run.start(), run.end()), run.sides().unwrap())
            }
        };
        let rails = self
            .rails
            .get(&(subject.clone(), request.stretch()))
            .into_iter()
            .flatten()
            .filter(|(rail, _)| request.rails().contains(rail))
            .cloned()
            .collect();
        let evidence = Evidence {
            source: source(),
            locator: format!("handrails:{}", subject.local_id),
            exact: false,
            witness: None,
            place: None,
        };
        if let (WalkingStretch::Flight, Some(parts)) =
            (request.stretch(), self.turning.get(subject))
        {
            // A turning flight's pitch line ends at 1.12 m along its last
            // part.
            return HandrailEvidence::try_in_parts(
                request.clone(),
                parts.clone(),
                (point(0.0), point(1.12)),
                rails,
                evidence,
            );
        }
        HandrailEvidence::try_new(request.clone(), x(), pitch, sides, rails, evidence)
    }
}

/// A rail across `left` .. `right`, along `start` .. `end`, its top
/// `lowest` .. `highest` above the pitch line; its rises over the extension
/// beyond each end, where stated.
fn rail(
    (left, right): (f64, f64),
    (start, end): (f64, f64),
    (lowest, highest): (f64, f64),
    (bottom, top): (Option<f64>, Option<f64>),
) -> RailMeasurement {
    let height = |value: f64| MeasuredInterval::try_new(value - 1e-9, value + 1e-9).unwrap();
    let rise =
        |value: Option<f64>| value.map(|value| MeasuredInterval::try_new(value, value).unwrap());
    RailMeasurement::try_new(
        (point(start), point(end)),
        (point(left), point(right)),
        height(lowest),
        height(highest),
    )
    .unwrap()
    .with_rises(rise(bottom), rise(top))
    .unwrap()
}

/// Boxes in plan that obstruct any clearance footprint they overlap.
#[derive(Default)]
struct Floor {
    blockers: Vec<(ObjectId, [f64; 2], [f64; 2])>,
}

impl Floor {
    fn blocker(mut self, object: &str, min: [f64; 2], max: [f64; 2]) -> Self {
        self.blockers.push((id(object), min, max));
        self
    }
}

impl FreeSpaceService for Floor {
    fn assess_clearance(
        &self,
        request: &ClearanceRequest,
    ) -> Result<ClearanceOutcome, FreeSpaceError> {
        let ClearanceShape::Box(shape) = request.shape() else {
            return Err(FreeSpaceError::Unavailable("boxes only".into()));
        };
        let frame = request.frame();
        let [cx, cy, _] = frame.origin().coordinates_metres();
        let ([rx, ry, _], [fx, fy, _]) = (frame.right().components(), frame.forward().components());
        let (w, d) = (shape.width_metres() / 2.0, shape.depth_metres() / 2.0);
        let corners = [(-w, -d), (w, -d), (w, d), (-w, d)]
            .map(|(a, b)| [cx + a * rx + b * fx, cy + a * ry + b * fy]);
        let low = [0, 1].map(|axis| {
            corners
                .iter()
                .map(|c| c[axis])
                .fold(f64::INFINITY, f64::min)
        });
        let high = [0, 1].map(|axis| {
            corners
                .iter()
                .map(|c| c[axis])
                .fold(f64::NEG_INFINITY, f64::max)
        });
        let blockers: Vec<ObjectId> = self
            .blockers
            .iter()
            .filter(|(object, min, max)| {
                request.obstacles().contains(object)
                    && (0..2)
                        .all(|axis| min[axis] < high[axis] - 1e-9 && max[axis] > low[axis] + 1e-9)
            })
            .map(|(object, _, _)| object.clone())
            .collect();
        let evidence = Evidence::exact(source(), "free-space");
        if blockers.is_empty() {
            Ok(ClearanceOutcome::Clear(CompleteClearanceEvidence::try_new(
                request.clone(),
                evidence,
            )?))
        } else {
            Ok(ClearanceOutcome::Obstructed(ObstructionEvidence::try_new(
                request.clone(),
                blockers,
                evidence,
            )?))
        }
    }

    fn find_placement(&self, _: &PlacementRequest) -> Result<PlacementOutcome, FreeSpaceError> {
        Err(FreeSpaceError::Unavailable("no placements".into()))
    }

    fn measure_free_area(&self, _: &FreeAreaRequest) -> Result<FreeAreaEvidence, FreeSpaceError> {
        Err(FreeSpaceError::Unavailable("no areas".into()))
    }
}

fn model() -> Model {
    Model::default()
        .object("regular", "flight")
        .object("irregular", "flight")
        .object("winder", "flight")
        .object("gentle", "ramp")
        .object("steep", "ramp")
        .object("beam", "beam")
        .object("duct", "beam")
        .object("slab", "slab")
        .object("floor", "slab")
        .object("hall", "space")
        .object("left_rail", "railing")
        .object("low_rail", "railing")
        .object("short_rail", "railing")
        .object("ramp_rail", "railing")
        .object("lower_piece", "railing")
        .object("upper_piece", "railing")
        .object("door", "door")
        .object("bin", "furniture")
}

fn stairs() -> Stairs {
    Stairs::default()
        .flight(flight("regular", &[0.17, 0.17, 0.17, 0.17], 0.0))
        .flight(flight("irregular", &[0.17, 0.17, 0.21, 0.17], 0.0))
        .ramp(ramp("gentle", &[(0.5, 6.0), (0.5, 6.0)]))
        .ramp(ramp("steep", &[(0.5, 3.0)]))
}

const STAIR: &str = "axioval:capability.stair-geometry";
const RAMP: &str = "axioval:capability.ramp-geometry";

fn check_stairs(
    model: Model,
    stairs: Stairs,
    parameters: Vec<(&str, ParameterValue)>,
) -> CapabilityEvaluation {
    held(
        model,
        &StairGeometryCheck,
        &rule(STAIR, kind("flight"), parameters),
        |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(stairs)))
                .unwrap();
        },
    )
}

#[test]
fn an_irregular_riser_is_found_from_the_flight_geometry() {
    let evaluation = check_stairs(
        model(),
        stairs(),
        vec![
            ("riser_maximum", metres(0.19)),
            ("riser_tolerance", metres(0.005)),
            ("going_minimum", metres(0.26)),
            ("step_length_minimum", metres(0.59)),
            ("step_length_maximum", metres(0.65)),
            ("maximum_risers", ParameterValue::Integer { value: 18 }),
        ],
    );
    assert_eq!(
        findings(&evaluation),
        [
            (
                "irregular".into(),
                "riser 3 of 4 is 0.21 m; at most 0.19 m required".into()
            ),
            (
                "irregular".into(),
                "step length (2r + g) 2 of 3 is 0.7 m; 0.59 m to 0.65 m required".into()
            ),
            (
                "irregular".into(),
                "risers differ by 0.04 m (0.17 m, 0.17 m, 0.21 m, 0.17 m); at most 0.005 m \
                 allowed"
                    .into()
            ),
        ]
    );
    // The finding cites the flight as the measured `flight_rise` read it.
    assert!(
        evaluation.findings()[0].evidence[0]
            .locator
            .ends_with("tread-flight:irregular"),
        "{:?}",
        evaluation.findings()[0].evidence
    );
    // The flight in pieces cannot be measured and says so.
    assert_eq!(
        unevaluated(&evaluation),
        [("winder".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

#[test]
fn a_flight_exactly_at_its_bounds_passes() {
    let evaluation = check_stairs(
        model(),
        stairs(),
        vec![
            ("riser_minimum", metres(0.17)),
            ("riser_maximum", metres(0.21)),
            ("going_minimum", metres(0.28)),
            ("going_maximum", metres(0.28)),
            ("maximum_rise", metres(0.72)),
            ("minimum_risers", ParameterValue::Integer { value: 4 }),
        ],
    );
    assert!(
        evaluation.findings().is_empty(),
        "{:?}",
        findings(&evaluation)
    );
}

#[test]
fn too_many_risers_and_too_high_a_flight_are_found() {
    let evaluation = check_stairs(
        model(),
        stairs(),
        vec![
            ("maximum_risers", ParameterValue::Integer { value: 3 }),
            ("maximum_rise", metres(0.6)),
        ],
    );
    let found: Vec<String> = findings(&evaluation)
        .into_iter()
        .filter(|(object, _)| object == "regular")
        .map(|(_, message)| message)
        .collect();
    assert_eq!(
        found,
        [
            "the flight has 4 risers; at most 3 allowed",
            "the flight rises 0.68 m; at most 0.6 m allowed",
        ]
    );
    assert_deviation(
        deviation_of(&evaluation, "the flight has 4 risers"),
        (1.0 / 3.0, 1.0 / 3.0),
    );
    let rise = deviation_of(&evaluation, "the flight rises 0.68 m");
    assert!(rise.0 > 0.13 && rise.1 < 0.14, "{rise:?}");
}

#[test]
fn a_riser_straddling_its_bound_is_not_evaluated() {
    let stairs = Stairs::default().flight(flight("regular", &[0.19; 4], 0.001));
    let evaluation = check_stairs(model(), stairs, vec![("riser_maximum", metres(0.19))]);
    assert!(evaluation.findings().is_empty());
    assert!(
        unevaluated(&evaluation)
            .contains(&("regular".into(), NotEvaluatedReason::IncompleteEvidence))
    );
}

/// The flight `regular` whose last tread may be followed by a further riser.
fn open_ended(risers: &[f64]) -> Stairs {
    let flight = flight("regular", risers, 0.0)
        .with_arrival(Arrival::Open("two floors lie there".into()))
        .unwrap();
    Stairs::default().flight(flight)
}

/// What `regular` misses and leaves open, by message.
fn regular(evaluation: &CapabilityEvaluation) -> (Vec<String>, Vec<String>) {
    (
        findings(evaluation)
            .into_iter()
            .map(|(_, message)| message)
            .collect(),
        evaluation
            .not_evaluated_outcomes()
            .iter()
            .filter(|outcome| {
                outcome
                    .object_id()
                    .is_some_and(|object| object.local_id == "regular")
            })
            .map(|outcome| outcome.message().to_owned())
            .collect(),
    )
}

#[test]
fn a_last_riser_not_known_opens_only_what_it_decides() {
    let integer = |value| ParameterValue::Integer { value };
    let ask = |risers: &[f64], parameters| {
        regular(&check_stairs(model(), open_ended(risers), parameters))
    };
    // Even risers of 0.17 m: every check a further one could fail is open.
    let (found, open) = ask(
        &[0.17; 4],
        vec![
            ("riser_maximum", metres(0.19)),
            ("riser_tolerance", metres(0.005)),
            ("maximum_risers", integer(4)),
            ("maximum_rise", metres(0.9)),
            ("forbid_open_risers", boolean(true)),
        ],
    );
    assert_eq!(found, Vec::<String>::new());
    let why = "whether a further riser follows the last tread is not known: two floors lie there";
    assert_eq!(
        open,
        [
            format!("riser 5 ({why}) not measured"),
            format!("the flight has 4 or 5 risers ({why}); at most 4 allowed"),
            format!(
                "the flight rises between 0.68 m and 1.18 m, which straddles at most 0.9 m: {why}"
            ),
            why.to_owned(),
            format!(
                "whether riser 1 of 4 or riser 2 of 4 or riser 3 of 4 or riser 4 of 4 or riser 5 \
                 ({why}) is closed is not measured"
            ),
        ]
    );
    // What the measured steps decide stays decided: goings and widths, a
    // rise that holds whatever follows, a count it cannot break.
    let (found, open) = ask(
        &[0.17; 4],
        vec![
            ("going_minimum", metres(0.28)),
            ("going_tolerance", metres(0.005)),
            ("step_length_maximum", metres(0.65)),
            ("nosing_maximum", metres(0.05)),
            ("width_minimum", metres(1.2)),
            ("maximum_rise", metres(1.2)),
            ("minimum_risers", integer(4)),
            ("maximum_risers", integer(5)),
        ],
    );
    assert_eq!((found, open), (vec![], vec![]));
    // And so does every measured miss.
    let (found, open) = ask(
        &[0.17, 0.27, 0.17],
        vec![
            ("riser_maximum", metres(0.19)),
            ("riser_tolerance", metres(0.005)),
            ("maximum_risers", integer(2)),
            ("maximum_rise", metres(0.5)),
        ],
    );
    assert_eq!(open, Vec::<String>::new());
    assert_eq!(
        found,
        [
            "riser 2 of 3 is 0.27 m; at most 0.19 m required",
            "the flight has 3 risers; at most 2 allowed",
            "the flight rises between 0.61 m and 1.11 m; at most 0.5 m allowed",
            "risers differ by 0.1 m (0.17 m, 0.27 m, 0.17 m); at most 0.005 m allowed",
        ]
    );
}

fn beams() -> Selector {
    kind("beam")
}

#[test]
fn too_little_headroom_is_found_under_the_lowest_obstacle() {
    let stairs = stairs()
        .above("regular", "beam", 1.95)
        .above("regular", "duct", 2.3)
        .above("irregular", "duct", 2.3);
    let evaluation = check_stairs(
        model(),
        stairs,
        vec![
            ("minimum_headroom", metres(2.0)),
            ("headroom_obstacles", selector(beams())),
        ],
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "regular".into(),
            "headroom above the walking surface is 1.95 m under test:model/beam; at least 2 m \
             required"
                .into()
        )]
    );
    assert_eq!(evaluation.findings()[0].related, [id("beam")]);
}

#[test]
fn an_undecided_obstacle_blocks_a_pass_but_not_a_shortfall() {
    let tall = Selector::AllOf {
        operands: vec![
            kind("beam"),
            Selector::Property {
                property_set: Some("P".into()),
                property: "Exposed".into(),
                operator: ComparisonOperator::Equals,
                value: Some(boolean(true)),
                case_sensitive: true,
                trim: false,
                quantifier: None,
                precision: None,
            },
        ],
    };
    let model = || {
        model()
            .value("beam", "P", "Exposed", PropertyValue::Boolean(true))
            .unreadable("duct")
    };
    let stairs = || {
        stairs()
            .above("regular", "beam", 1.95)
            .above("irregular", "beam", 2.5)
    };
    let evaluation = check_stairs(
        model(),
        stairs(),
        vec![
            ("minimum_headroom", metres(2.0)),
            ("headroom_obstacles", selector(tall)),
        ],
    );
    let found: Vec<String> = findings(&evaluation).into_iter().map(|(o, _)| o).collect();
    assert_eq!(found, ["regular"]);
    assert!(
        unevaluated(&evaluation)
            .contains(&("irregular".into(), NotEvaluatedReason::IncompleteEvidence))
    );
}

#[test]
fn stair_declarations_are_checked() {
    for parameters in [
        vec![],
        vec![("minimum_headroom", metres(2.0))],
        vec![
            ("riser_minimum", metres(0.2)),
            ("riser_maximum", metres(0.1)),
        ],
        vec![("riser_maximum", number(0.2))],
    ] {
        let evaluation = check_stairs(model(), stairs(), parameters);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
    let evaluation = model().evaluate(
        &StairGeometryCheck,
        &rule(STAIR, kind("flight"), vec![("riser_maximum", metres(0.19))]),
    );
    assert_eq!(
        unevaluated(&evaluation),
        [("-".into(), NotEvaluatedReason::MissingService)]
    );
}

fn limit(slope: f64, length: Option<f64>, rise: Option<f64>) -> TableRow {
    let mut row = TableRow::new();
    row.insert("maximum_slope".into(), number(slope));
    if let Some(length) = length {
        row.insert("maximum_length".into(), metres(length));
    }
    if let Some(rise) = rise {
        row.insert("maximum_rise".into(), metres(rise));
    }
    row
}

/// `rule` on `model` run by `capability`'s template, held to the
/// implementation it replaced under `Parity::contract()` on the same
/// context (`common::Held`): every fixture is a parity check.
fn held(
    model: Model,
    capability: &'static (dyn axioval_engine::RuleCapability + Sync),
    rule: &axioval_engine::CompiledRule,
    register: impl FnOnce(&mut axioval_engine::ServiceRegistry),
) -> CapabilityEvaluation {
    let reference: &'static (dyn axioval_engine::RuleCapability + Sync) = if capability.id() == RAMP
    {
        &axioval_rules::reference::RampGeometry
    } else {
        &axioval_rules::reference::StairGeometry
    };
    model.evaluate_measured_once(&common::Held(capability, reference), rule, register)
}

fn check_ramps(parameters: Vec<(&str, ParameterValue)>) -> CapabilityEvaluation {
    held(
        model(),
        &RampGeometryCheck,
        &rule(RAMP, kind("ramp"), parameters),
        |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(stairs())))
                .unwrap();
        },
    )
}

#[test]
fn a_ramp_too_steep_for_its_run_is_found() {
    // 1:12 up to 0.5 m of rise, or 1:6 over runs of at most 2 m.
    let evaluation = check_ramps(vec![(
        "slope_limits",
        ParameterValue::Table {
            value: vec![
                limit(1.0 / 12.0, None, Some(0.5)),
                limit(1.0 / 6.0, Some(2.0), None),
            ],
        },
    )]);
    assert_eq!(
        findings(&evaluation),
        [(
            "steep".into(),
            "run 1 of 1 rises 0.5 m over 3 m, a slope of 0.166667; required slope at most \
             0.083333 rising at most 0.5 m; or slope at most 0.166667 over at most 2 m"
                .into()
        )]
    );
    // The finding cites the ramp's runs, as the measured `run_count`
    // read them from the walking-surface service.
    assert!(
        evaluation.findings()[0].evidence[0]
            .locator
            .ends_with("sloped-runs:steep"),
        "{:?}",
        evaluation.findings()[0].evidence
    );
    // The nearest row: 3 m over its 2 m run, 50 % beyond it.
    assert_deviation(deviation_of(&evaluation, "run 1 of 1"), (0.5, 0.5));
    assert!(evaluation.not_evaluated_outcomes().is_empty());
}

#[test]
fn ramp_runs_of_unequal_slope_are_found() {
    let evaluation = check_ramps(vec![("slope_tolerance", number(0.0))]);
    assert!(
        findings(&evaluation).is_empty(),
        "{:?}",
        findings(&evaluation)
    );
    let evaluation = held(
        model(),
        &RampGeometryCheck,
        &rule(RAMP, kind("ramp"), vec![("slope_tolerance", number(0.01))]),
        |services| {
            let stairs = Stairs::default().ramp(ramp("gentle", &[(0.5, 6.0), (0.5, 5.0)]));
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(stairs)))
                .unwrap();
        },
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "gentle".into(),
            "run slopes differ by 0.016667 (0.083333, 0.1); at most 0.01 allowed".into()
        )]
    );
    // The steep ramp is not measured here and says so.
    assert_eq!(
        unevaluated(&evaluation),
        [("steep".into(), NotEvaluatedReason::BackendUnavailable)]
    );
}

fn slabs() -> ParameterValue {
    selector(kind("slab"))
}

#[test]
fn a_narrow_flight_and_a_shallow_landing_are_found() {
    let stairs = stairs()
        .flight(wide_flight("regular", &[0.17; 4], 0.0, 1.0))
        .landing("regular", WalkingEnd::FlightTop, "slab", Some((0.9, 1.0)))
        .landing(
            "regular",
            WalkingEnd::FlightBottom,
            "floor",
            Some((3.0, 4.0)),
        )
        .landing("irregular", WalkingEnd::FlightTop, "slab", Some((1.5, 1.5)));
    let evaluation = check_stairs(
        model(),
        stairs,
        vec![
            ("width_minimum", metres(1.1)),
            ("landing_objects", slabs()),
            ("landing_depth_minimum", metres(1.0)),
            ("landing_at_least_walking_width", boolean(true)),
        ],
    );
    assert_eq!(
        findings(&evaluation),
        [
            (
                "regular".into(),
                "the flight is 1 m wide; at least 1.1 m required".into()
            ),
            (
                "regular".into(),
                "the landing at the top of the flight is 0.9 m deep; at least 1 m and the \
                 flight's width (1 m) required"
                    .into()
            ),
        ]
    );
    let landing = &evaluation.findings()[1];
    assert_eq!(landing.related, [id("slab")]);
    // It cites the landing measured at that end.
    assert!(
        landing
            .evidence
            .iter()
            .any(|evidence| evidence.locator.starts_with("landings;")),
        "{:?}",
        landing.evidence
    );
    // The flight in pieces is not measured; no landing at the bottom of `irregular`
    // is nothing to check.
    assert_eq!(
        unevaluated(&evaluation),
        [("winder".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

#[test]
fn a_missing_landing_is_found_only_when_required_and_decided() {
    let stairs = || {
        stairs()
            .landing("regular", WalkingEnd::FlightTop, "slab", Some((1.5, 1.5)))
            .landing("regular", WalkingEnd::FlightBottom, "floor", None)
            .landing("irregular", WalkingEnd::FlightBottom, "floor", None)
            .landing("irregular", WalkingEnd::FlightTop, "slab", None)
    };
    let evaluation = check_stairs(
        model(),
        stairs(),
        vec![
            ("landing_objects", selector(kind("slab"))),
            ("landings_required", boolean(true)),
        ],
    );
    assert!(
        findings(&evaluation).is_empty(),
        "{:?}",
        findings(&evaluation)
    );
    // Only the landing slab carries landings now.
    let model = || {
        model()
            .value("slab", "P", "Landing", PropertyValue::Boolean(true))
            .value("floor", "P", "Landing", PropertyValue::Boolean(false))
    };
    let landing = Selector::Property {
        property_set: Some("P".into()),
        property: "Landing".into(),
        operator: ComparisonOperator::Equals,
        value: Some(boolean(true)),
        case_sensitive: true,
        trim: false,
        quantifier: None,
        precision: None,
    };
    let evaluation = check_stairs(
        model().unreadable("beam"),
        stairs(),
        vec![
            ("landing_objects", selector(landing.clone())),
            ("landings_required", boolean(true)),
        ],
    );
    // The beam's selection is undecided: it might carry the missing
    // landings, so they are not found.
    assert!(findings(&evaluation).is_empty());
    assert!(
        unevaluated(&evaluation)
            .contains(&("regular".into(), NotEvaluatedReason::IncompleteEvidence))
    );
    let evaluation = check_stairs(
        model(),
        stairs(),
        vec![
            ("landing_objects", selector(landing)),
            ("landings_required", boolean(true)),
        ],
    );
    assert_eq!(
        findings(&evaluation),
        [
            (
                "irregular".into(),
                "no selected slab or landing meets the bottom of the flight".into()
            ),
            (
                "regular".into(),
                "no selected slab or landing meets the bottom of the flight".into()
            ),
        ]
    );
}

#[test]
fn a_landing_filling_no_rectangle_or_beside_an_unmeasured_flight_is_not_evaluated() {
    let stairs = stairs()
        .flight({
            // Treads without sides: the flight's width is unknown.
            let treads = vec![
                Tread::try_new(point(0.17), point(0.0), point(0.28)).unwrap(),
                Tread::try_new(point(0.34), point(0.28), point(0.56)).unwrap(),
            ];
            let evidence = Evidence::exact(source(), "tread-flight:irregular");
            TreadFlight::try_new(
                straight("irregular"),
                WalkingLine::Straight(x()),
                point(0.0),
                point(0.34),
                treads,
                evidence,
            )
            .unwrap()
        })
        .landing("regular", WalkingEnd::FlightTop, "slab", None)
        .landing("irregular", WalkingEnd::FlightTop, "slab", Some((2.0, 2.0)));
    let evaluation = check_stairs(
        model(),
        stairs,
        vec![
            ("landing_objects", slabs()),
            ("landing_at_least_walking_width", boolean(true)),
        ],
    );
    assert!(findings(&evaluation).is_empty());
    let messages: Vec<String> = evaluation
        .not_evaluated_outcomes()
        .iter()
        .map(|outcome| outcome.message().to_owned())
        .collect();
    assert!(
        messages.iter().any(|message| message
            == "the landing test:model/slab at the top of the flight fills no rectangle along \
                the walking direction, so its size is not measured"),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|message| message
            == "the flight's width is not measured, so the landing at the top of the flight \
                is not compared with it"),
        "{messages:?}"
    );
}

#[test]
fn too_little_headroom_below_a_flight_is_found_over_a_space_floor() {
    let stairs = stairs()
        .below("regular", "hall", 1.5)
        .below("irregular", "hall", 2.4);
    let evaluation = check_stairs(
        model(),
        stairs,
        vec![
            ("minimum_headroom_below", metres(2.0)),
            ("headroom_below_spaces", selector(kind("space"))),
        ],
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "regular".into(),
            "headroom below the flight is 1.5 m over the floor of test:model/hall; at least 2 m \
             required"
                .into()
        )]
    );
    assert_eq!(evaluation.findings()[0].related, [id("hall")]);
}

#[test]
fn landing_and_below_declarations_are_checked() {
    for parameters in [
        vec![("landing_depth_minimum", metres(1.0))],
        vec![("landing_objects", slabs())],
        vec![("minimum_headroom_below", metres(2.0))],
        vec![("headroom_below_spaces", selector(kind("space")))],
        vec![
            ("width_minimum", metres(1.2)),
            ("width_maximum", metres(1.0)),
        ],
    ] {
        let evaluation = check_stairs(model(), stairs(), parameters);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

#[test]
fn ramp_widths_and_run_landings_are_checked_per_run() {
    let evaluation = held(
        model(),
        &RampGeometryCheck,
        &rule(
            RAMP,
            kind("ramp"),
            vec![
                ("width_minimum", metres(1.2)),
                ("landing_objects", slabs()),
                ("landing_depth_minimum", metres(1.5)),
            ],
        ),
        |services| {
            let stairs = stairs()
                .landing(
                    "gentle",
                    WalkingEnd::RunBottom(0),
                    "gentle",
                    Some((1.5, 1.5)),
                )
                .landing("gentle", WalkingEnd::RunTop(0), "gentle", Some((1.2, 1.5)))
                .landing(
                    "gentle",
                    WalkingEnd::RunBottom(1),
                    "gentle",
                    Some((1.5, 1.5)),
                )
                .landing("gentle", WalkingEnd::RunTop(1), "slab", Some((2.0, 1.5)));
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(stairs)))
                .unwrap();
        },
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "gentle".into(),
            "the landing at the top of run 1 of 2 is 1.2 m deep; at least 1.5 m required".into()
        )]
    );
    // The ramp's own landing relates nothing else.
    assert!(evaluation.findings()[0].related.is_empty());
    let evaluation = held(
        model(),
        &RampGeometryCheck,
        &rule(RAMP, kind("ramp"), vec![("width_minimum", metres(1.8))]),
        |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(stairs())))
                .unwrap();
        },
    );
    assert_eq!(
        findings(&evaluation),
        [
            (
                "gentle".into(),
                "run width 1 of 2 is 1.5 m, run width 2 of 2 is 1.5 m; at least 1.8 m required"
                    .into()
            ),
            (
                "steep".into(),
                "run width 1 of 1 is 1.5 m; at least 1.8 m required".into()
            ),
        ]
    );
}

/// A service measuring flights only refuses landings and the clearance
/// below, and the checks say so rather than pass.
#[test]
fn a_service_without_landings_leaves_them_not_evaluated() {
    struct FlightsOnly;
    impl WalkingSurfaceService for FlightsOnly {
        fn measure_tread_flight(
            &self,
            request: &TreadFlightRequest,
        ) -> Result<TreadFlight, WalkingSurfaceError> {
            stairs().measure_tread_flight(request)
        }
        fn measure_sloped_runs(
            &self,
            object: &ObjectId,
        ) -> Result<SlopedSurface, WalkingSurfaceError> {
            stairs().measure_sloped_runs(object)
        }
        fn measure_headroom(
            &self,
            request: &HeadroomRequest,
        ) -> Result<Headroom, WalkingSurfaceError> {
            stairs().measure_headroom(request)
        }
    }
    let evaluation = held(
        model(),
        &StairGeometryCheck,
        &rule(
            STAIR,
            kind("flight"),
            vec![
                ("landing_objects", slabs()),
                ("landings_required", boolean(true)),
                ("minimum_headroom_below", metres(2.0)),
                ("headroom_below_spaces", selector(kind("space"))),
            ],
        ),
        |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(FlightsOnly)))
                .unwrap();
        },
    );
    assert!(evaluation.findings().is_empty());
    let regular = evaluation
        .not_evaluated_outcomes()
        .iter()
        .filter(|outcome| outcome.object_id() == Some(&id("regular")))
        .count();
    // Both ends and the clearance below.
    assert_eq!(regular, 3);
}

fn handrail_parameters(
    extra: Vec<(&'static str, ParameterValue)>,
) -> Vec<(&'static str, ParameterValue)> {
    let mut parameters = vec![
        ("handrail_objects", selector(kind("railing"))),
        ("handrail_reach_across", metres(0.2)),
        ("handrail_reach_above", metres(1.5)),
    ];
    parameters.extend(extra);
    parameters
}

const LEVEL: (Option<f64>, Option<f64>) = (Some(0.0), Some(0.0));

#[test]
fn handrails_too_low_too_short_sloping_or_on_one_side_are_found() {
    let stairs = stairs()
        .rail(
            "regular",
            WalkingStretch::Flight,
            "left_rail",
            rail((1.25, 1.3), (-0.3, 1.14), (0.9, 0.9), LEVEL),
        )
        .rail(
            "regular",
            WalkingStretch::Flight,
            "low_rail",
            rail((-0.1, -0.05), (-0.1, 1.14), (0.75, 0.76), (None, Some(0.0))),
        )
        .rail(
            "irregular",
            WalkingStretch::Flight,
            "short_rail",
            rail(
                (1.25, 1.3),
                (-0.3, 1.14),
                (0.9, 0.9),
                (Some(0.0), Some(0.05)),
            ),
        );
    let evaluation = check_stairs(
        model(),
        stairs,
        handrail_parameters(vec![
            ("handrail_height_minimum", metres(0.8)),
            ("handrail_height_maximum", metres(1.0)),
            ("handrail_extension_minimum", metres(0.3)),
            ("handrail_sides", string("both")),
        ]),
    );
    let (low, short) = (id("low_rail"), id("short_rail"));
    assert_eq!(
        findings(&evaluation),
        [
            (
                "irregular".into(),
                format!(
                    "the top of handrail {short} rises or falls 0.05 m over the 0.3 m beyond the \
                     top of the flight; it must continue level"
                )
            ),
            (
                "irregular".into(),
                "a handrail runs along the left side of the flight only (seen climbing); both \
                 sides required"
                    .into()
            ),
            (
                "regular".into(),
                format!(
                    "handrail {low} runs 0.75 m above the pitch line of the flight at its \
                     lowest; 0.8 m to 1 m required"
                )
            ),
            (
                "regular".into(),
                format!(
                    "handrail {low} reaches 0.1 m beyond the bottom of the flight; at least 0.3 \
                     m required"
                )
            ),
        ]
    );
    let too_low = &evaluation.findings()[2];
    assert_eq!(too_low.related, [low]);
    assert!(
        too_low
            .evidence
            .iter()
            .any(|evidence| evidence.locator.starts_with("rail_heights;"))
    );
    // The flight in pieces is not measured.
    assert_eq!(
        unevaluated(&evaluation),
        [("winder".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

/// `regular`'s left rail in two pieces 0.1 m apart: the lower reaches 0.3 m
/// beyond the bottom, the upper 0.3 m beyond the top, neither beyond both.
/// Its right rail is one piece.
fn in_pieces() -> Stairs {
    stairs()
        .rail(
            "regular",
            WalkingStretch::Flight,
            "lower_piece",
            rail((1.25, 1.3), (-0.3, 0.4), (0.9, 0.9), (Some(0.0), None)),
        )
        .rail(
            "regular",
            WalkingStretch::Flight,
            "upper_piece",
            rail((1.25, 1.3), (0.5, 1.14), (0.9, 0.9), (None, Some(0.0))),
        )
        .rail(
            "regular",
            WalkingStretch::Flight,
            "left_rail",
            rail((-0.1, -0.05), (-0.3, 1.14), (0.9, 0.9), LEVEL),
        )
}

fn piece_parameters(gap: f64) -> Vec<(&'static str, ParameterValue)> {
    handrail_parameters(vec![
        ("handrail_height_minimum", metres(0.8)),
        ("handrail_extension_minimum", metres(0.3)),
        ("handrail_gap_maximum", metres(gap)),
        ("handrail_sides", string("one")),
    ])
}

#[test]
fn a_handrail_in_pieces_extends_from_its_ends_and_its_gaps_are_found() {
    // `irregular`'s left pieces lie one within the other.
    let stairs = in_pieces()
        .rail(
            "irregular",
            WalkingStretch::Flight,
            "lower_piece",
            rail((1.25, 1.3), (-0.3, 1.14), (0.9, 0.9), LEVEL),
        )
        .rail(
            "irregular",
            WalkingStretch::Flight,
            "upper_piece",
            rail((1.3, 1.35), (0.0, 0.84), (0.9, 0.9), (None, None)),
        );
    let evaluation = check_stairs(model(), stairs, piece_parameters(0.05));
    let (lower, upper) = (id("lower_piece"), id("upper_piece"));
    assert_eq!(
        findings(&evaluation),
        [(
            "regular".into(),
            format!(
                "handrail pieces {lower} and {upper} along the left side of the flight leave a \
                 gap of 0.1 m in plan; at most 0.05 m allowed"
            )
        )]
    );
    assert_eq!(
        evaluation.findings()[0].related,
        [lower.clone(), upper.clone()]
    );
    let messages: Vec<String> = evaluation
        .not_evaluated_outcomes()
        .iter()
        .filter(|outcome| outcome.object_id() == Some(&id("irregular")))
        .map(|outcome| outcome.message().to_owned())
        .collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
    for what in ["extension", "continuity"] {
        assert!(
            messages.iter().any(|message| message.starts_with(&format!(
                "the handrails along the left side of the flight ({lower}, {upper}) lie beside or \
                 within one another"
            )) && message
                .ends_with(&format!("so its {what} is not measured"))),
            "{messages:?}"
        );
    }
}

#[test]
fn a_handrail_in_pieces_within_the_allowed_gap_passes() {
    let evaluation = check_stairs(model(), in_pieces(), piece_parameters(0.15));
    assert!(
        findings(&evaluation)
            .iter()
            .all(|(object, _)| object != "regular"),
        "{:?}",
        findings(&evaluation)
    );
    assert!(
        !unevaluated(&evaluation)
            .iter()
            .any(|(object, _)| object == "regular"),
        "{:?}",
        unevaluated(&evaluation)
    );
}

#[test]
fn handrails_on_both_sides_are_required_above_a_width() {
    let stairs = || {
        stairs().rail(
            "regular",
            WalkingStretch::Flight,
            "left_rail",
            rail((1.25, 1.3), (-0.3, 1.14), (0.9, 0.9), LEVEL),
        )
    };
    let sides = |width: f64| {
        handrail_parameters(vec![
            ("handrail_sides", string("one")),
            ("handrail_both_sides_above_width", metres(width)),
        ])
    };
    // Both flights are 1.2 m wide.
    let evaluation = check_stairs(model(), stairs(), sides(1.0));
    assert_eq!(
        findings(&evaluation),
        [
            (
                "irregular".into(),
                "no selected handrail runs along a side of the flight; both sides required".into()
            ),
            (
                "regular".into(),
                "a handrail runs along the left side of the flight only (seen climbing); both \
                 sides required"
                    .into()
            ),
        ]
    );
    let evaluation = check_stairs(model(), stairs(), sides(1.5));
    assert_eq!(
        findings(&evaluation),
        [(
            "irregular".into(),
            "no selected handrail runs along a side of the flight; one side required".into()
        )]
    );
}

#[test]
fn an_undecided_rail_leaves_a_missing_side_and_a_pass_not_evaluated() {
    let stairs = stairs().rail(
        "regular",
        WalkingStretch::Flight,
        "left_rail",
        rail((1.25, 1.3), (-0.3, 1.14), (0.9, 0.9), LEVEL),
    );
    let handrail = Selector::Property {
        property_set: Some("P".into()),
        property: "Handrail".into(),
        operator: ComparisonOperator::Equals,
        value: Some(boolean(true)),
        case_sensitive: true,
        trim: false,
        quantifier: None,
        precision: None,
    };
    let evaluation = check_stairs(
        model()
            .value("left_rail", "P", "Handrail", PropertyValue::Boolean(true))
            .unreadable("low_rail"),
        stairs,
        vec![
            ("handrail_objects", selector(handrail)),
            ("handrail_reach_across", metres(0.2)),
            ("handrail_reach_above", metres(1.5)),
            ("handrail_height_minimum", metres(0.8)),
            ("handrail_sides", string("both")),
        ],
    );
    assert!(
        findings(&evaluation).is_empty(),
        "{:?}",
        findings(&evaluation)
    );
    let undecided = unevaluated(&evaluation);
    for flight in ["regular", "irregular"] {
        assert!(
            undecided.contains(&(flight.into(), NotEvaluatedReason::IncompleteEvidence)),
            "{undecided:?}"
        );
    }
}

#[test]
fn handrail_and_ramp_end_declarations_are_checked() {
    for parameters in [
        vec![("handrail_sides", string("both"))],
        handrail_parameters(vec![]),
        handrail_parameters(vec![("handrail_sides", string("three"))]),
        handrail_parameters(vec![
            ("handrail_sides", string("both")),
            ("handrail_both_sides_above_width", metres(1.0)),
        ]),
        vec![
            ("handrail_objects", selector(kind("railing"))),
            ("handrail_extension_minimum", metres(0.3)),
        ],
    ] {
        let evaluation = check_stairs(model(), stairs(), parameters);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
    for parameters in [
        vec![("end_space_depth", metres(1.5))],
        vec![("landing_doors", selector(kind("door")))],
        vec![
            ("landing_doors", selector(kind("door"))),
            ("landing_door_height", metres(2.0)),
        ],
        vec![
            ("end_space_depth", metres(0.0)),
            ("end_space_width", metres(1.5)),
            ("end_space_height", metres(2.0)),
            ("end_space_obstacles", selector(kind("furniture"))),
        ],
    ] {
        let evaluation = check_ramps(parameters);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
    // A flight's landing doors are declared as a ramp's.
    let evaluation = check_stairs(
        model(),
        stairs(),
        vec![("landing_doors", selector(kind("door")))],
    );
    assert_eq!(
        unevaluated(&evaluation),
        [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
    );
}

/// A service measuring flights only refuses handrails, and the check says
/// so rather than find them missing.
#[test]
fn a_service_without_handrails_leaves_them_not_evaluated() {
    struct FlightsOnly;
    impl WalkingSurfaceService for FlightsOnly {
        fn measure_tread_flight(
            &self,
            request: &TreadFlightRequest,
        ) -> Result<TreadFlight, WalkingSurfaceError> {
            stairs().measure_tread_flight(request)
        }
        fn measure_sloped_runs(
            &self,
            object: &ObjectId,
        ) -> Result<SlopedSurface, WalkingSurfaceError> {
            stairs().measure_sloped_runs(object)
        }
        fn measure_headroom(
            &self,
            request: &HeadroomRequest,
        ) -> Result<Headroom, WalkingSurfaceError> {
            stairs().measure_headroom(request)
        }
    }
    let evaluation = held(
        model(),
        &StairGeometryCheck,
        &rule(
            STAIR,
            kind("flight"),
            handrail_parameters(vec![("handrail_sides", string("one"))]),
        ),
        |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(FlightsOnly)))
                .unwrap();
        },
    );
    assert!(evaluation.findings().is_empty());
    assert!(
        unevaluated(&evaluation)
            .contains(&("regular".into(), NotEvaluatedReason::IncompleteEvidence))
    );
}

fn check_ramps_with(
    stairs: Stairs,
    floor: Option<Floor>,
    parameters: Vec<(&str, ParameterValue)>,
) -> CapabilityEvaluation {
    let (stairs, floor) = (Arc::new(stairs), floor.map(Arc::new));
    held(
        model(),
        &RampGeometryCheck,
        &rule(RAMP, kind("ramp"), parameters),
        move |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(stairs.clone()))
                .unwrap();
            if let Some(floor) = &floor {
                services
                    .register(FreeSpaceServiceHandle::new(floor.clone()))
                    .unwrap();
            }
        },
    )
}

#[test]
fn ramp_handrails_end_spaces_and_landing_doors_are_found() {
    // `gentle` runs 0 .. 6 and 7.5 .. 13.5 m along x, `steep` 0 .. 3 m,
    // both 1.5 m wide from y = 0. Every stated landing runs along x from 0.
    let stairs = || {
        stairs()
            .rail(
                "gentle",
                WalkingStretch::Run(0),
                "ramp_rail",
                rail((-0.1, -0.05), (-0.3, 6.3), (0.9, 0.9), LEVEL),
            )
            .rail(
                "gentle",
                WalkingStretch::Run(1),
                "ramp_rail",
                rail((-0.1, -0.05), (7.2, 13.8), (0.9, 0.9), LEVEL),
            )
            .rail(
                "steep",
                WalkingStretch::Run(0),
                "ramp_rail",
                rail((-0.1, -0.05), (0.0, 3.3), (0.9, 0.9), (None, Some(0.0))),
            )
            .landing("gentle", WalkingEnd::RunTop(1), "slab", Some((2.0, 1.5)))
    };
    let floor = || {
        Floor::default()
            .blocker("door", [0.5, 0.2], [1.0, 0.4])
            .blocker("bin", [3.5, 0.5], [4.0, 1.0])
    };
    let parameters = || {
        handrail_parameters(vec![
            ("handrail_height_minimum", metres(0.8)),
            ("handrail_extension_minimum", metres(0.3)),
            ("handrail_sides", string("one")),
            ("landing_objects", slabs()),
            ("landing_doors", selector(kind("door"))),
            ("landing_door_height", metres(2.0)),
            ("end_space_depth", metres(1.5)),
            ("end_space_width", metres(1.5)),
            ("end_space_height", metres(2.0)),
            ("end_space_obstacles", selector(kind("furniture"))),
        ])
    };
    let evaluation = check_ramps_with(stairs(), Some(floor()), parameters());
    let (door, rail, bin) = (id("door"), id("ramp_rail"), id("bin"));
    assert_eq!(
        findings(&evaluation),
        [
            (
                "gentle".into(),
                format!("door {door} stands on the landing at the top of run 2 of 2")
            ),
            (
                "steep".into(),
                format!(
                    "handrail {rail} reaches 0 m beyond the bottom of run 1 of 1; at least 0.3 m \
                     required"
                )
            ),
            (
                "steep".into(),
                format!(
                    "{bin} obstructs the free space at the top of the ramp (1.5 m deep, 1.5 m \
                     wide)"
                )
            ),
        ]
    );
    assert_eq!(evaluation.findings()[0].related, [door]);
    assert_eq!(evaluation.findings()[2].related, [bin]);
    assert!(
        unevaluated(&evaluation).is_empty(),
        "{:?}",
        unevaluated(&evaluation)
    );

    // Without a free-space service, end spaces and doors are not checked.
    let evaluation = check_ramps_with(stairs(), None, parameters());
    assert_eq!(findings(&evaluation).len(), 1);
    let undecided = unevaluated(&evaluation);
    // Two end spaces each, and the one landing's doors.
    assert_eq!(undecided.len(), 5, "{undecided:?}");
}

#[test]
fn a_ramp_needs_a_landing_at_every_run_end_when_required() {
    let stairs = stairs()
        .landing("steep", WalkingEnd::RunBottom(0), "floor", None)
        .landing("gentle", WalkingEnd::RunBottom(0), "floor", None)
        .landing("gentle", WalkingEnd::RunTop(0), "gentle", None)
        .landing("gentle", WalkingEnd::RunBottom(1), "gentle", None)
        .landing("gentle", WalkingEnd::RunTop(1), "slab", None);
    let evaluation = check_ramps_with(
        stairs,
        None,
        vec![
            ("landing_objects", slabs()),
            ("landings_required", boolean(true)),
        ],
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "steep".into(),
            "no selected slab or landing meets the top of run 1 of 1".into()
        )]
    );
}

fn degrees(value: f64) -> ParameterValue {
    ParameterValue::Quantity {
        value,
        unit: "deg".into(),
    }
}

/// A turning flight of five treads, 0.18 m risers: two straight treads,
/// two winders turning 35° each, and a straight tread. Along its centre
/// line every going is 0.28 m; along a line from its inner side the
/// winders' goings are 0.22 m. The straight treads are 0.9 m wide.
fn winder() -> Parts {
    winding([35.0_f64.to_radians(); 2])
}

/// [`winder`] whose two winders turn by these angles, in radians.
fn winding([first, second]: [f64; 2]) -> Parts {
    let build = |fronts: [f64; 5]| -> Vec<Tread> {
        [0.0_f64, 0.0, first, first + second, first + second]
            .iter()
            .zip(fronts)
            .enumerate()
            .map(|(step, (angle, front))| {
                let (sin, cos) = angle.sin_cos();
                #[allow(clippy::cast_precision_loss)]
                let elevation = 0.18 * (step + 1) as f64;
                let tread = Tread::try_new(point(elevation), point(front), point(front + 0.3))
                    .unwrap()
                    .with_nosing(PlanSegment::try_new([0.0, 0.0], [cos, sin], 0.0).unwrap())
                    .with_riser_below(RiserClosure::Closed);
                if (2..4).contains(&step) {
                    tread
                } else {
                    tread.with_sides(point(0.0), point(0.9)).unwrap()
                }
            })
            .collect()
    };
    let treads = build([0.0, 0.28, 0.56, 0.84, 1.12]);
    Parts {
        line: WalkingLine::Turning(vec![
            [0.14, 0.45],
            [0.42, 0.45],
            [0.7, 0.55],
            [0.85, 0.8],
            [0.9, 1.1],
        ]),
        base: point(0.0),
        top: treads.last().unwrap().elevation(),
        inner: Some(build([0.0, 0.28, 0.5, 0.72, 1.0])),
        treads,
        evidence: Evidence::exact(source(), "tread-flight:winder"),
        arrival: Arrival::Shown,
    }
}

#[test]
fn sharp_winders_are_found() {
    let evaluation = check_stairs(
        model(),
        stairs().parts("winder", winder()),
        vec![("winder_angle_maximum", degrees(30.0))],
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "winder".into(),
            "winder angle 2 of 4 is 35°, winder angle 3 of 4 is 35°; at most 30° required".into()
        )]
    );
    // Flights whose nosings are not measured are not evaluated.
    let unevaluated = unevaluated(&evaluation);
    assert!(unevaluated.contains(&("regular".into(), NotEvaluatedReason::IncompleteEvidence)));
    let message = evaluation
        .not_evaluated_outcomes()
        .iter()
        .map(|outcome| outcome.message().to_owned())
        .find(|message| message.contains("winder angle"))
        .unwrap();
    assert!(
        message.starts_with(
            "winder angle 1 of 3, winder angle 2 of 3, winder angle 3 of 3 not measured"
        ),
        "{message}"
    );

    // Within the bound, nothing is found.
    let evaluation = check_stairs(
        model(),
        stairs().parts("winder", winder()),
        vec![("winder_angle_maximum", degrees(35.0))],
    );
    assert!(
        findings(&evaluation).is_empty(),
        "{:?}",
        findings(&evaluation)
    );
}

#[test]
fn a_turning_flight_is_walked_where_the_rule_places_its_line() {
    let centre = check_stairs(
        model(),
        stairs().parts("winder", winder()),
        vec![("going_minimum", metres(0.25))],
    );
    assert!(findings(&centre).is_empty(), "{:?}", findings(&centre));
    let inner = check_stairs(
        model(),
        stairs().parts("winder", winder()),
        vec![
            ("going_minimum", metres(0.25)),
            ("walking_line_offset", metres(0.3)),
        ],
    );
    assert_eq!(
        findings(&inner),
        [(
            "winder".into(),
            "going 2 of 4 is 0.22 m, going 3 of 4 is 0.22 m; at least 0.25 m required".into()
        )]
    );
}

#[test]
fn open_risers_are_found_when_forbidden() {
    use RiserClosure::{Closed, NotMeasured, Open};
    let closing = |risers: [RiserClosure; 4], object: &str| {
        let mut parts = Parts::from(flight(object, &[0.17; 4], 0.0));
        parts.treads = parts
            .treads
            .iter()
            .zip(risers)
            .map(|(tread, riser)| tread.with_riser_below(riser))
            .collect();
        parts
    };
    let stairs = Stairs::default()
        .parts("regular", closing([Closed, Open, Open, Closed], "regular"))
        .parts(
            "irregular",
            closing([NotMeasured, Closed, Closed, Closed], "irregular"),
        )
        .parts("winder", closing([Closed; 4], "winder"));
    let evaluation = check_stairs(model(), stairs, vec![("forbid_open_risers", boolean(true))]);
    assert_eq!(
        findings(&evaluation),
        [(
            "regular".into(),
            "riser 2 of 4 is open, riser 3 of 4 is open; closed risers required".into()
        )]
    );
    assert_eq!(
        unevaluated(&evaluation),
        [("irregular".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
    assert!(
        evaluation.not_evaluated_outcomes()[0]
            .message()
            .contains("whether riser 1 of 4 is closed is not measured")
    );
}

#[test]
fn walking_line_and_winder_declarations_are_checked() {
    for parameters in [
        vec![("walking_line_offset", metres(0.0))],
        vec![("winder_angle_maximum", metres(0.3))],
        vec![("width_minimum", degrees(1.0))],
        vec![("forbid_open_risers", number(1.0))],
    ] {
        let evaluation = check_stairs(model(), stairs(), parameters);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

/// A turning flight has headroom below it measured as any flight's, but no
/// width (its winders taper); a service refusing its landings and handrails
/// (a winder at an end, a rail it cannot place) leaves those checks not
/// evaluated rather than judged on a frame the flight does not have.
#[test]
fn a_turning_flight_keeps_its_headroom_below_and_leaves_width_landings_and_rails_open() {
    let stairs = Stairs::default()
        .parts("winder", winder())
        .below("winder", "hall", 1.8)
        .landing("winder", WalkingEnd::FlightTop, "slab", Some((2.0, 2.0)))
        .rail(
            "winder",
            WalkingStretch::Flight,
            "left_rail",
            rail((0.95, 1.0), (-0.3, 1.14), (0.9, 0.9), LEVEL),
        );
    let evaluation = check_stairs(
        model(),
        stairs,
        handrail_parameters(vec![
            ("width_minimum", metres(0.8)),
            ("landing_objects", slabs()),
            ("landings_required", boolean(true)),
            ("minimum_headroom_below", metres(2.0)),
            ("headroom_below_spaces", selector(kind("space"))),
            ("handrail_height_minimum", metres(0.8)),
        ]),
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "winder".into(),
            "headroom below the flight is 1.8 m over the floor of test:model/hall; at least 2 m \
             required"
                .into()
        )]
    );
    let messages: Vec<String> = evaluation
        .not_evaluated_outcomes()
        .iter()
        .filter(|outcome| outcome.object_id() == Some(&id("winder")))
        .map(|outcome| outcome.message().to_owned())
        .collect();
    assert_eq!(messages.len(), 4, "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|message| message.starts_with("the flight's width is not measured")),
        "{messages:?}"
    );
    for end in ["bottom", "top"] {
        assert!(
            messages.iter().any(|message| message
                .starts_with(&format!("landing at the {end} of the flight: "))
                && message.contains("turning flight")),
            "{messages:?}"
        );
    }
    assert!(
        messages
            .iter()
            .any(|message| message.contains("handrails") && message.contains("turning flight")),
        "{messages:?}"
    );
}

/// A service placing a turning flight's landings and handrails in its
/// straight parts: the landing compared with the tread meeting it, and the
/// handrail along a side extending from its first piece's part at the
/// bottom and its last piece's at the top.
#[test]
fn a_turning_flights_landings_and_rails_are_judged_in_its_parts() {
    // `winder` climbs along x over its first two treads (0.9 m wide), then
    // along y; across y (towards -x) its upper part spans -1.2 .. -0.3.
    let y = MetricDirection::try_new([0.0, 1.0, 0.0]).unwrap();
    let parts = vec![
        StretchPart::try_new(x(), (point(0.0), point(0.9))).unwrap(),
        StretchPart::try_new(y, (point(-1.2), point(-0.3))).unwrap(),
    ];
    let stairs = Stairs::default()
        .parts("winder", winder())
        .in_parts("winder", parts)
        .landing("winder", WalkingEnd::FlightTop, "slab", Some((2.0, 0.8)))
        // The left rail: along the lower part from 0.3 m before the foot,
        // on along the upper part to 0.3 m past the top, overlapping at
        // the turn.
        .rail(
            "winder",
            WalkingStretch::Flight,
            "left_rail",
            rail((0.95, 1.0), (-0.3, 0.6), (0.9, 0.9), (Some(0.0), None)),
        )
        .rail(
            "winder",
            WalkingStretch::Flight,
            "upper_piece",
            rail((-0.25, -0.2), (0.5, 1.42), (0.9, 0.9), (None, Some(0.0))).in_part(1),
        )
        // The right rail runs along the upper part only.
        .rail(
            "winder",
            WalkingStretch::Flight,
            "low_rail",
            rail((-1.3, -1.25), (0.5, 1.42), (0.9, 0.9), (None, Some(0.0))).in_part(1),
        );
    let evaluation = check_stairs(
        model(),
        stairs,
        handrail_parameters(vec![
            ("landing_objects", slabs()),
            ("landing_at_least_walking_width", boolean(true)),
            ("handrail_height_minimum", metres(0.8)),
            ("handrail_extension_minimum", metres(0.3)),
            ("handrail_gap_maximum", metres(0.05)),
            ("handrail_sides", string("both")),
        ]),
    );
    let low = id("low_rail");
    let winder: Vec<(String, String)> = findings(&evaluation)
        .into_iter()
        .filter(|(object, _)| object == "winder")
        .collect();
    assert_eq!(
        winder,
        [
            (
                "winder".into(),
                "the landing at the top of the flight is 0.8 m wide; at least the flight's width \
                 (0.9 m) required"
                    .into()
            ),
            (
                "winder".into(),
                format!(
                    "handrail {low} runs along a later straight part of the flight only, so it \
                     does not reach beyond the bottom of the flight; at least 0.3 m required"
                )
            ),
        ]
    );
    assert!(
        !unevaluated(&evaluation)
            .iter()
            .any(|(object, _)| object == "winder"),
        "{:?}",
        evaluation.not_evaluated_outcomes()
    );
}

/// Doors standing 0 .. 2.1 m high, whatever their level.
struct DoorHeights;

impl axioval_engine::VerticalExtentService for DoorHeights {
    fn measure_vertical_extent(
        &self,
        object: &ObjectId,
    ) -> Result<axioval_engine::VerticalExtent, axioval_engine::VerticalExtentError> {
        axioval_engine::VerticalExtent::try_new(
            object.clone(),
            ElevationInterval::exact(0.0).unwrap(),
            ElevationInterval::exact(2.1).unwrap(),
            Evidence::exact(source(), format!("extent:{}", object.local_id)),
        )
    }
}

#[test]
fn a_door_swinging_over_a_ramp_landing_is_found() {
    use common::doors::{Doors, hinged};
    // Every stated landing runs from x 0 to 2 and y 0 to 1.5. `door`,
    // hinged at (1, 2), swings south over it; turned to swing north, it
    // sweeps y 2 .. 2.9 and misses it.
    let landing = || stairs().landing("gentle", WalkingEnd::RunTop(1), "slab", Some((2.0, 1.5)));
    let run = |open: [f64; 3], heights: bool| {
        let doors = move || {
            Doors::default().door(
                "door",
                vec![hinged([1.0, 2.0, 0.0], [-1.0, 0.0, 0.0], open, 0.9, false)],
                1.0,
                None,
            )
        };
        held(
            model(),
            &RampGeometryCheck,
            &rule(
                RAMP,
                kind("ramp"),
                vec![
                    ("landing_objects", slabs()),
                    ("landing_doors", selector(kind("door"))),
                    ("landing_door_height", metres(2.0)),
                    ("landing_door_swing", boolean(true)),
                ],
            ),
            |services| {
                services
                    .register(WalkingSurfaceServiceHandle::new(Arc::new(landing())))
                    .unwrap();
                services
                    .register(FreeSpaceServiceHandle::new(Arc::new(Floor::default())))
                    .unwrap();
                services.register(doors().handle()).unwrap();
                if heights {
                    services
                        .register(axioval_engine::VerticalExtentServiceHandle::new(Arc::new(
                            DoorHeights,
                        )))
                        .unwrap();
                }
            },
        )
    };
    let evaluation = run([0.0, -1.0, 0.0], true);
    assert_eq!(
        findings(&evaluation),
        [(
            "gentle".into(),
            format!(
                "door {} swings over the landing at the top of run 2 of 2",
                id("door")
            )
        )]
    );
    assert_eq!(evaluation.findings()[0].related, [id("door")]);
    // Without its height the door may stand on another level.
    let evaluation = run([0.0, -1.0, 0.0], false);
    assert!(findings(&evaluation).is_empty());
    assert_eq!(
        unevaluated(&evaluation),
        [("gentle".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
    // Swinging away, it passes, height or not.
    let evaluation = run([0.0, 1.0, 0.0], false);
    assert!(findings(&evaluation).is_empty() && unevaluated(&evaluation).is_empty());
}

#[test]
fn a_door_on_or_swinging_over_a_stair_landing_is_found() {
    use common::doors::{Doors, hinged};
    // The landing at the top of `regular` runs from x 0 to 2 and y 0 to
    // 1.2, 0.68 m up. `door`, hinged at (1, 1.7), swings south over it;
    // turned to swing north, it sweeps y 1.7 .. 2.6 and misses it.
    let landing = || stairs().landing("regular", WalkingEnd::FlightTop, "slab", Some((2.0, 1.2)));
    let run = |open: [f64; 3], swing: bool, floor: Floor| {
        let doors = Doors::default().door(
            "door",
            vec![hinged([1.0, 1.7, 0.0], [-1.0, 0.0, 0.0], open, 0.9, false)],
            1.0,
            None,
        );
        let mut parameters = vec![
            ("landing_objects", slabs()),
            ("landing_doors", selector(kind("door"))),
            ("landing_door_height", metres(2.0)),
        ];
        if swing {
            parameters.push(("landing_door_swing", boolean(true)));
        }
        held(
            model(),
            &StairGeometryCheck,
            &rule(STAIR, kind("flight"), parameters),
            |services| {
                services
                    .register(WalkingSurfaceServiceHandle::new(Arc::new(landing())))
                    .unwrap();
                services
                    .register(FreeSpaceServiceHandle::new(Arc::new(floor)))
                    .unwrap();
                services.register(doors.handle()).unwrap();
                services
                    .register(axioval_engine::VerticalExtentServiceHandle::new(Arc::new(
                        DoorHeights,
                    )))
                    .unwrap();
            },
        )
    };
    let door = id("door");
    // Standing on the landing.
    let evaluation = run(
        [0.0, 1.0, 0.0],
        false,
        Floor::default().blocker("door", [0.5, 0.2], [1.0, 0.4]),
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "regular".into(),
            format!("door {door} stands on the landing at the top of the flight")
        )]
    );
    assert_eq!(
        evaluation.findings()[0].related,
        std::slice::from_ref(&door)
    );
    // Swinging over it from beside it.
    let evaluation = run([0.0, -1.0, 0.0], true, Floor::default());
    assert_eq!(
        findings(&evaluation),
        [(
            "regular".into(),
            format!("door {door} swings over the landing at the top of the flight")
        )]
    );
    assert_eq!(evaluation.findings()[0].related, [door]);
    // Swinging away, it passes; the flight in pieces is not measured.
    let evaluation = run([0.0, 1.0, 0.0], true, Floor::default());
    assert!(findings(&evaluation).is_empty());
    assert_eq!(
        unevaluated(&evaluation),
        [("winder".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

fn check_stairs_with(
    stairs: Stairs,
    floor: Option<Floor>,
    parameters: Vec<(&str, ParameterValue)>,
) -> CapabilityEvaluation {
    held(
        model(),
        &StairGeometryCheck,
        &rule(STAIR, kind("flight"), parameters),
        |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(stairs)))
                .unwrap();
            if let Some(floor) = floor {
                services
                    .register(FreeSpaceServiceHandle::new(Arc::new(floor)))
                    .unwrap();
            }
        },
    )
}

fn minus_x() -> MetricDirection {
    MetricDirection::try_new([-1.0, 0.0, 0.0]).unwrap()
}

/// A free space before a flight's first step and after its last: a
/// cupboard 1 m before the bottom riser obstructs a 1.5 m end space, not a
/// 0.9 m one.
#[test]
fn a_cupboard_before_the_bottom_riser_obstructs_a_flights_end_space() {
    // `regular` climbs along x from its first riser at x 0 to its last
    // tread's nosing at 0.84 m, 1.2 m wide from y 0; the bin stands 1 m to
    // 1.2 m before the first riser.
    let stairs = || {
        stairs()
            .end("regular", WalkingEnd::FlightBottom, minus_x(), 0.0)
            .end("regular", WalkingEnd::FlightTop, x(), 0.84)
            .end("irregular", WalkingEnd::FlightBottom, minus_x(), 0.0)
            .end("irregular", WalkingEnd::FlightTop, x(), 0.84)
    };
    let floor = || Floor::default().blocker("bin", [-1.2, 0.4], [-1.0, 0.8]);
    let parameters = |depth: f64| {
        vec![
            ("end_space_depth", metres(depth)),
            ("end_space_width", metres(1.2)),
            ("end_space_height", metres(2.0)),
            ("end_space_obstacles", selector(kind("furniture"))),
        ]
    };
    let evaluation = check_stairs_with(stairs(), Some(floor()), parameters(1.5));
    let bin = id("bin");
    assert_eq!(
        findings(&evaluation),
        [
            (
                "irregular".into(),
                format!(
                    "{bin} obstructs the free space at the bottom of the flight (1.5 m deep, \
                     1.2 m wide)"
                )
            ),
            (
                "regular".into(),
                format!(
                    "{bin} obstructs the free space at the bottom of the flight (1.5 m deep, \
                     1.2 m wide)"
                )
            ),
        ]
    );
    assert_eq!(evaluation.findings()[0].related, [bin]);
    // The flight in pieces is not measured.
    assert_eq!(
        unevaluated(&evaluation),
        [("winder".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
    let evaluation = check_stairs_with(stairs(), Some(floor()), parameters(0.9));
    assert!(findings(&evaluation).is_empty());
    // Without the free-space service the end spaces are not checked.
    let evaluation = check_stairs_with(stairs(), None, parameters(1.5));
    assert!(findings(&evaluation).is_empty());
    assert_eq!(unevaluated(&evaluation).len(), 5);
}

/// `regular`'s treads overhanging the one below by 2 cm, every riser
/// closed.
fn overhung() -> TreadFlight {
    let treads: Vec<Tread> = (0..4_u8)
        .map(|step| {
            let (elevation, front) = (0.17 * f64::from(step + 1), 0.28 * f64::from(step));
            Tread::try_new(point(elevation), point(front), point(front + 0.3))
                .unwrap()
                .with_sides(point(0.0), point(1.2))
                .unwrap()
                .with_riser_below(RiserClosure::Closed)
        })
        .collect();
    let top = treads.last().unwrap().elevation();
    TreadFlight::try_new(
        straight("regular"),
        WalkingLine::Straight(x()),
        point(0.0),
        top,
        treads,
        Evidence::exact(source(), "tread-flight:regular"),
    )
    .unwrap()
}

/// A maximum bounds the extension, and from the riser the top extension
/// loses the last tread's overhang.
#[test]
fn a_handrail_extension_is_bounded_and_measured_from_the_riser() {
    // The rail reaches 0.3 m beyond both ends of the pitch line.
    let rails = |stairs: Stairs| {
        stairs.rail(
            "regular",
            WalkingStretch::Flight,
            "left_rail",
            rail((1.25, 1.3), (-0.3, 1.14), (0.9, 0.9), LEVEL),
        )
    };
    let evaluation = check_stairs(
        model(),
        rails(stairs()),
        handrail_parameters(vec![("handrail_extension_maximum", metres(0.25))]),
    );
    let rail = id("left_rail");
    assert_eq!(
        findings(&evaluation),
        [
            (
                "regular".into(),
                format!(
                    "handrail {rail} reaches 0.3 m beyond the bottom of the flight; at most 0.25 \
                     m required"
                )
            ),
            (
                "regular".into(),
                format!(
                    "handrail {rail} reaches 0.3 m beyond the top of the flight; at most 0.25 m \
                     required"
                )
            ),
        ]
    );
    // From the riser: the closed first riser lies under the first nosing,
    // the last 2 cm behind the last nosing.
    let from_riser = |minimum: f64| {
        handrail_parameters(vec![
            ("handrail_extension_minimum", metres(minimum)),
            ("handrail_extension_from", string("riser")),
        ])
    };
    let evaluation = check_stairs(
        model(),
        rails(stairs().flight(overhung())),
        from_riser(0.29),
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "regular".into(),
            format!(
                "handrail {rail} reaches 0.28 m beyond the top riser of the flight; at least \
                 0.29 m required"
            )
        )]
    );
    // Measured from the nosing it passes.
    let evaluation = check_stairs(
        model(),
        rails(stairs().flight(overhung())),
        handrail_parameters(vec![("handrail_extension_minimum", metres(0.29))]),
    );
    assert!(findings(&evaluation).is_empty());
    // A first riser that is not measured may lie anywhere under the first
    // tread, and a last one not measured is unknown.
    let evaluation = check_stairs(model(), rails(stairs()), from_riser(0.35));
    assert!(findings(&evaluation).is_empty());
    let undecided: Vec<_> = evaluation
        .not_evaluated_outcomes()
        .iter()
        .filter(|outcome| {
            outcome
                .object_id()
                .is_some_and(|id| id.local_id == "regular")
        })
        .map(|outcome| outcome.message().to_owned())
        .collect();
    assert_eq!(undecided.len(), 2, "{undecided:?}");
    assert!(
        undecided[0].contains("beyond the bottom riser of the flight, which straddles"),
        "{undecided:?}"
    );
    assert!(undecided[1].contains("is not known"), "{undecided:?}");
    // The riser applies to stairs, with an extension bound.
    for parameters in [
        handrail_parameters(vec![
            ("handrail_sides", string("one")),
            ("handrail_extension_from", string("riser")),
        ]),
        handrail_parameters(vec![
            ("handrail_extension_minimum", metres(0.3)),
            ("handrail_extension_from", string("tread")),
        ]),
        handrail_parameters(vec![
            ("handrail_extension_minimum", metres(0.3)),
            ("handrail_extension_maximum", metres(0.2)),
        ]),
    ] {
        let evaluation = check_stairs(model(), stairs(), parameters);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

#[test]
fn winders_too_gentle_are_found_and_straight_treads_are_not_winders() {
    let check = |minimum: f64| {
        check_stairs(
            model(),
            stairs().parts("winder", winder()),
            vec![("winder_angle_minimum", degrees(minimum))],
        )
    };
    let evaluation = check(40.0);
    assert_eq!(
        findings(&evaluation),
        [(
            "winder".into(),
            "winder angle 2 of 4 is 35°, winder angle 3 of 4 is 35°; at least 40° required for a \
             winder"
                .into()
        )]
    );
    assert!(unevaluated(&evaluation).is_empty());
    let evaluation = check(30.0);
    assert!(findings(&evaluation).is_empty());
    assert!(unevaluated(&evaluation).is_empty());
    let evaluation = check_stairs(
        model(),
        stairs(),
        vec![
            ("winder_angle_minimum", degrees(40.0)),
            ("winder_angle_maximum", degrees(30.0)),
        ],
    );
    assert_eq!(
        unevaluated(&evaluation),
        [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
    );
}

/// #557, #560: an angle meets its limit within what a nanometre at either end
/// of its two nosings, here 1 m long, turns it: 0.8 of that beyond is met, 1.2
/// is not.
#[test]
fn a_winder_angle_is_judged_within_the_rounding_once() {
    let limit = 0.5_f64;
    for (off, found) in [(0.0, 0), (0.8 * 4e-9, 0), (1.2 * 4e-9, 1)] {
        for (name, angle) in [
            ("winder_angle_maximum", limit + off),
            ("winder_angle_minimum", limit - off),
        ] {
            let evaluation = check_stairs(
                model(),
                stairs().parts("winder", winding([angle, angle])),
                vec![(
                    name,
                    ParameterValue::Quantity {
                        value: limit,
                        unit: "rad".into(),
                    },
                )],
            );
            let wound = findings(&evaluation)
                .into_iter()
                .filter(|(object, _)| object == "winder");
            assert_eq!(wound.count(), found, "{name} {off:e}");
        }
    }
}

/// #557, #560: a slope meets its limit within what 2 nm of its rise and its
/// length move it, never the 2 nm themselves: 0.8 of that beyond is met, 1.2
/// is not.
#[test]
fn a_slope_is_judged_within_the_rounding_of_its_lengths() {
    let slope = 0.05_f64;
    let rounding = 2e-9 * (1.0 + slope) / 8.0;
    for (share, found) in [(0.0, 0), (0.8, 0), (1.2, 1), (3.0, 1)] {
        let steep = slope + share * rounding;
        let evaluation = held(
            Model::default().object("r", "ramp"),
            &RampGeometryCheck,
            &rule(
                RAMP,
                kind("ramp"),
                vec![(
                    "slope_limits",
                    ParameterValue::Table {
                        value: vec![limit(slope, None, None)],
                    },
                )],
            ),
            |services| {
                let stairs = Stairs::default().ramp(ramp("r", &[(steep * 8.0, 8.0)]));
                services
                    .register(WalkingSurfaceServiceHandle::new(Arc::new(stairs)))
                    .unwrap();
            },
        );
        assert_eq!(findings(&evaluation).len(), found, "{share}");
    }
}

/// A ramp's two end landings take their own minimums; the landing between
/// its runs the general one.
#[test]
fn a_ramps_end_landings_have_their_own_minimums() {
    let stairs = stairs()
        .landing(
            "gentle",
            WalkingEnd::RunBottom(0),
            "floor",
            Some((1.4, 1.5)),
        )
        .landing("gentle", WalkingEnd::RunTop(0), "gentle", Some((1.4, 1.5)))
        .landing(
            "gentle",
            WalkingEnd::RunBottom(1),
            "gentle",
            Some((1.4, 1.5)),
        )
        .landing("gentle", WalkingEnd::RunTop(1), "slab", Some((1.6, 1.5)));
    let evaluation = check_ramps_with(
        stairs,
        None,
        vec![
            ("landing_objects", slabs()),
            ("landing_depth_minimum", metres(1.2)),
            ("end_landing_depth_minimum", metres(1.5)),
        ],
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "gentle".into(),
            "the landing at the bottom of run 1 of 2 is 1.4 m deep; at least 1.5 m required".into()
        )]
    );
}

/// A flight like `flight`, four 0.17 m risers, standing on `base`.
fn raised_flight(object: &str, base: f64) -> TreadFlight {
    let treads: Vec<Tread> = (0..4_u8)
        .map(|step| {
            let (elevation, front) = (base + 0.17 * f64::from(step + 1), 0.28 * f64::from(step));
            Tread::try_new(point(elevation), point(front), point(front + 0.28))
                .unwrap()
                .with_sides(point(0.0), point(1.2))
                .unwrap()
        })
        .collect();
    let top = treads.last().unwrap().elevation();
    TreadFlight::try_new(
        straight(object),
        WalkingLine::Straight(x()),
        point(base),
        top,
        treads,
        Evidence::exact(source(), format!("tread-flight:{object}")),
    )
    .unwrap()
}

/// Distances in space between pairs of rails; nothing has a box.
#[derive(Default)]
struct Rails(BTreeMap<(String, String), f64>);

impl Rails {
    fn apart(mut self, a: &str, b: &str, distance: f64) -> Self {
        self.0.insert((a.into(), b.into()), distance);
        self.0.insert((b.into(), a.into()), distance);
        self
    }
}

impl ProximityService for Rails {
    fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        Err(ProximityError::Unavailable)
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        Err(ProximityError::Unavailable)
    }

    fn measure_distance(
        &self,
        request: &ProximityRequest,
    ) -> Result<ProjectedDistanceEvidence, ProximityError> {
        let pair = (
            request.subject().local_id.clone(),
            request.counterpart().local_id.clone(),
        );
        let distance = self.0.get(&pair).copied().unwrap_or(5.0);
        ProjectedDistanceEvidence::try_new(
            request.clone(),
            distance,
            distance,
            GeometryFidelity::Exact,
            Evidence::exact(source(), format!("distance:{}:{}", pair.0, pair.1)),
        )
        .and_then(common::beside)
    }
}

/// Stair `stair` of flights `lower` (0 to 0.68 m) and `upper` (0.68 to
/// 1.36 m), reached along `parts`, with the rails `l1` and `r1` along the
/// lower flight's left and right sides and `l2` and `r2` along the upper
/// one's, landing rail `r3`, slab `landing` and door `exit`.
fn two_flights() -> Model {
    Model::default()
        .object("stair", "stair")
        .object("lower", "flight")
        .object("upper", "flight")
        .object("landing", "slab")
        .object("exit", "door")
        .object("l1", "railing")
        .object("l2", "railing")
        .object("r1", "railing")
        .object("r2", "railing")
        .object("r3", "railing")
        .edge("parts", "stair", "lower")
        .edge("parts", "stair", "upper")
        .edge("parts", "stair", "landing")
}

fn two_flight_stairs() -> Stairs {
    let rail_at = |left: f64, right: f64| rail((left, right), (-0.3, 1.14), (0.9, 0.9), LEVEL);
    Stairs::default()
        .flight(raised_flight("lower", 0.0))
        .flight(raised_flight("upper", 0.68))
        .rail("lower", WalkingStretch::Flight, "l1", rail_at(1.25, 1.3))
        .rail("lower", WalkingStretch::Flight, "r1", rail_at(-0.1, -0.05))
        .rail("upper", WalkingStretch::Flight, "l2", rail_at(1.25, 1.3))
        .rail("upper", WalkingStretch::Flight, "r2", rail_at(-0.1, -0.05))
        .landing("lower", WalkingEnd::FlightTop, "landing", Some((1.5, 1.2)))
}

fn whole_parameters(
    extra: Vec<(&'static str, ParameterValue)>,
) -> Vec<(&'static str, ParameterValue)> {
    let mut parameters = vec![
        ("stair_path", common::strings(&["parts"])),
        ("stair_flights", selector(kind("flight"))),
    ];
    parameters.extend(extra);
    parameters
}

fn check_whole(
    stairs: Stairs,
    floor: Floor,
    rails: Rails,
    parameters: Vec<(&str, ParameterValue)>,
) -> CapabilityEvaluation {
    held(
        two_flights(),
        &StairGeometryCheck,
        &rule(STAIR, kind("stair"), parameters),
        |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(stairs)))
                .unwrap();
            services
                .register(FreeSpaceServiceHandle::new(Arc::new(floor)))
                .unwrap();
            services
                .register(ProximityServiceHandle::new(Arc::new(rails)))
                .unwrap();
        },
    )
}

/// A two-flight stair whose inner rail stops at the landing fails, unless
/// a selected door stands there; its rise is the whole stair's.
#[test]
fn a_stairs_inner_rail_must_continue_across_its_landing() {
    // The right rails are joined by the landing rail r3; the left rails
    // lie 1 m apart with nothing between them.
    let rails = || {
        Rails::default()
            .apart("r1", "r3", 0.0)
            .apart("r3", "r2", 0.0)
            .apart("l1", "l2", 1.0)
    };
    let parameters = |doors: bool| {
        let mut parameters = handrail_parameters(whole_parameters(vec![
            ("handrail_continuous_across_landings", boolean(true)),
            ("maximum_total_rise", metres(1.2)),
        ]));
        if doors {
            parameters.push(("landing_objects", slabs()));
            parameters.push(("handrail_break_doors", selector(kind("door"))));
            parameters.push(("landing_door_height", metres(2.0)));
        }
        parameters
    };
    let evaluation = check_whole(
        two_flight_stairs(),
        Floor::default(),
        rails(),
        parameters(false),
    );
    let (lower, upper) = (id("lower"), id("upper"));
    assert_eq!(
        findings(&evaluation),
        [
            (
                "stair".into(),
                "the stair rises 1.36 m from its lowest flight's base to its highest flight's \
                 top; at most 1.2 m allowed"
                    .into()
            ),
            (
                "stair".into(),
                format!(
                    "the handrail along the left side stops at the landing between {lower} and \
                     {upper}: {} and {} are not joined by selected rails within 0 m of each other",
                    id("l1"),
                    id("l2")
                )
            ),
        ]
    );
    assert!(
        unevaluated(&evaluation).is_empty(),
        "{:?}",
        unevaluated(&evaluation)
    );
    // A door standing in the wall beside the landing breaks the rail there.
    let floor = Floor::default().blocker("exit", [0.5, -0.15], [1.0, -0.05]);
    let evaluation = check_whole(two_flight_stairs(), floor, rails(), parameters(true));
    assert_eq!(common::flagged(&evaluation), ["stair"]);
    assert!(findings(&evaluation)[0].1.starts_with("the stair rises"));
    // A door elsewhere does not.
    let floor = Floor::default().blocker("exit", [5.0, 5.0], [6.0, 6.0]);
    let evaluation = check_whole(two_flight_stairs(), floor, rails(), parameters(true));
    assert_eq!(findings(&evaluation).len(), 2);
}

#[test]
fn a_stair_whose_top_flight_may_go_on_leaves_its_total_rise_open_near_the_limit() {
    let judged = |maximum: f64| {
        let upper = raised_flight("upper", 0.68)
            .with_arrival(Arrival::Open("no floor lies there".into()))
            .unwrap();
        let evaluation = check_whole(
            two_flight_stairs().flight(upper),
            Floor::default(),
            Rails::default(),
            whole_parameters(vec![("maximum_total_rise", metres(maximum))]),
        );
        let open: Vec<String> = evaluation
            .not_evaluated_outcomes()
            .iter()
            .map(|outcome| outcome.message().to_owned())
            .collect();
        (findings(&evaluation).len(), open)
    };
    // 1.36 m measured, and up to 0.5 m more.
    assert_eq!(judged(1.9), (0, vec![]));
    assert_eq!(judged(1.2), (1, vec![]));
    let (found, open) = judged(1.5);
    assert_eq!((found, open.len()), (0, 1), "{open:?}");
    assert!(
        open[0].contains("straddles at most 1.5 m allowed: whether a further riser follows ")
            && open[0].ends_with("is not known: no floor lies there"),
        "{open:?}"
    );
}

#[test]
fn whole_stair_declarations_are_checked() {
    for parameters in [
        vec![("maximum_total_rise", metres(3.0))],
        vec![
            ("stair_path", common::strings(&["parts"])),
            ("maximum_total_rise", metres(3.0)),
        ],
        handrail_parameters(whole_parameters(vec![(
            "handrail_break_doors",
            selector(kind("door")),
        )])),
        handrail_parameters(vec![("handrail_continuous_across_landings", boolean(true))]),
    ] {
        let evaluation = check_whole(
            two_flight_stairs(),
            Floor::default(),
            Rails::default(),
            parameters,
        );
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

/// Axis-aligned tactile strips in plan, each `(centre, half extents)`,
/// 5 mm thick on the floor at `z`.
#[derive(Clone, Default)]
struct Strips(BTreeMap<ObjectId, ([f64; 2], [f64; 2], f64)>);

impl Strips {
    fn strip(mut self, object: &str, centre: [f64; 2], half: [f64; 2], z: f64) -> Self {
        self.0.insert(id(object), (centre, half, z));
        self
    }

    fn get(&self, object: &ObjectId) -> Option<([f64; 2], [f64; 2], f64)> {
        self.0.get(object).copied()
    }
}

impl PlanSpanService for Strips {
    fn measure_diameter(&self, _: &ObjectId) -> Result<PlanLength, PlanSpanError> {
        Err(PlanSpanError::Unavailable("not measured here".into()))
    }

    fn measure_span(
        &self,
        _: &ObjectId,
        _: &ObjectId,
        _: PlanSpan,
    ) -> Result<PlanLength, PlanSpanError> {
        Err(PlanSpanError::Unavailable("not measured here".into()))
    }

    fn measure_rectangle(&self, object: &ObjectId) -> Result<PlanRectangle, PlanSpanError> {
        let (centre, half, _) = self
            .get(object)
            .ok_or_else(|| PlanSpanError::UnknownObject(object.clone()))?;
        PlanRectangle::try_new(
            object.clone(),
            centre,
            0.0,
            [[1.0, 0.0], [0.0, 1.0]],
            0.0,
            [(half[0], half[0]), (half[1], half[1])],
            RectangleOrientation::Unique,
            Evidence::exact(source(), format!("rectangle:{}", object.local_id)),
        )
    }
}

impl PlanAreaService for Strips {
    fn measure_footprint(&self, object: &ObjectId) -> Result<PlanArea, PlanAreaError> {
        let (_, half, _) = self
            .get(object)
            .ok_or_else(|| PlanAreaError::UnknownObject(object.clone()))?;
        let area = 4.0 * half[0] * half[1];
        PlanArea::try_new(
            area,
            area,
            Evidence::exact(source(), format!("footprint:{}", object.local_id)),
        )
    }

    fn measure_plan_overlap(&self, _: &ObjectId, _: &ObjectId) -> Result<PlanArea, PlanAreaError> {
        Err(PlanAreaError::Unavailable("not measured here".into()))
    }
}

impl VerticalExtentService for Strips {
    fn measure_vertical_extent(
        &self,
        object: &ObjectId,
    ) -> Result<VerticalExtent, VerticalExtentError> {
        let (_, _, z) = self
            .get(object)
            .ok_or_else(|| VerticalExtentError::UnknownObject(object.clone()))?;
        VerticalExtent::try_new(
            object.clone(),
            ElevationInterval::exact(z)?,
            ElevationInterval::exact(z + 0.005)?,
            Evidence::exact(source(), format!("extent:{}", object.local_id)),
        )
    }
}

fn tactile_parameters(
    extra: Vec<(&'static str, ParameterValue)>,
) -> Vec<(&'static str, ParameterValue)> {
    let mut parameters = vec![
        ("tactile_objects", selector(kind("tactile"))),
        ("tactile_offset", metres(0.3)),
        ("tactile_depth", metres(0.6)),
    ];
    parameters.extend(extra);
    parameters
}

fn check_tactile(
    model: Model,
    selected: &str,
    stairs: Stairs,
    strips: Strips,
    parameters: Vec<(&str, ParameterValue)>,
) -> CapabilityEvaluation {
    held(
        model,
        &StairGeometryCheck,
        &rule(STAIR, kind(selected), parameters),
        |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(stairs)))
                .unwrap();
            services
                .register(PlanSpanServiceHandle::new(Arc::new(strips.clone())))
                .unwrap();
            services
                .register(PlanAreaServiceHandle::new(Arc::new(strips.clone())))
                .unwrap();
            services
                .register(VerticalExtentServiceHandle::new(Arc::new(strips)))
                .unwrap();
        },
    )
}

/// A tactile strip 0.6 m deep must start 0.3 m before the first riser and
/// beyond the last, across the flight: a missing or a narrow one is found.
#[test]
fn a_missing_or_narrow_tactile_strip_is_found() {
    // `regular`'s first riser lies at x 0, `irregular`'s at x -10, both
    // leaving along -x at the bottom; both arrive at x 0.84 at the top.
    // `t1` covers x -0.9 to -0.3 across `regular` (y 0 to 1.2); `t2` only
    // x -10.6 to -10.3 before `irregular`.
    let stairs = stairs()
        .end("regular", WalkingEnd::FlightBottom, minus_x(), 0.0)
        .end("regular", WalkingEnd::FlightTop, x(), 0.84)
        .end("irregular", WalkingEnd::FlightBottom, minus_x(), 10.0)
        .end("irregular", WalkingEnd::FlightTop, x(), 20.0);
    let strips = Strips::default()
        .strip("t1", [-0.6, 0.6], [0.3, 0.6], 0.0)
        .strip("t2", [-10.45, 0.6], [0.15, 0.6], 0.0)
        // On the top landing of `irregular`, x 20.3 to 20.9, but a storey
        // lower.
        .strip("t3", [20.6, 0.6], [0.3, 0.6], -3.0);
    let model = model()
        .object("t1", "tactile")
        .object("t2", "tactile")
        .object("t3", "tactile");
    let evaluation = check_tactile(model, "flight", stairs, strips, tactile_parameters(vec![]));
    let what = |end: &str| {
        let (riser, place) = if end == "top" {
            ("last", "beyond")
        } else {
            ("first", "before")
        };
        format!(
            "the tactile strip at the {end} of the flight (0.6 m deep, 0.3 m {place} the {riser} \
             riser, across the flight)"
        )
    };
    assert_eq!(
        findings(&evaluation),
        [
            (
                "irregular".into(),
                format!(
                    "{} is not covered: {} leave part of it bare",
                    what("bottom"),
                    id("t2")
                )
            ),
            (
                "irregular".into(),
                format!("no selected tactile surface lies in {}", what("top"))
            ),
            (
                "regular".into(),
                format!("no selected tactile surface lies in {}", what("top"))
            ),
        ]
    );
    assert_eq!(evaluation.findings()[0].related, [id("t2")]);
    // The flight in pieces is not measured.
    assert_eq!(
        unevaluated(&evaluation),
        [("winder".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
}

/// In a whole stair the landings between flights need no strip unless the
/// rule asks for one there.
#[test]
fn tactile_strips_on_intermediate_landings_are_asked_for() {
    let evaluate = |intermediate: bool| {
        let parameters = tactile_parameters(whole_parameters(vec![(
            "tactile_on_intermediate_landings",
            boolean(intermediate),
        )]));
        check_tactile(
            two_flights(),
            "stair",
            two_flight_stairs(),
            Strips::default(),
            parameters,
        )
    };
    let ends = |evaluation: &CapabilityEvaluation| -> Vec<(String, bool)> {
        findings(evaluation)
            .into_iter()
            .map(|(flight, message)| (flight, message.contains("at the top")))
            .collect()
    };
    assert_eq!(
        ends(&evaluate(false)),
        [("lower".into(), false), ("upper".into(), true)]
    );
    assert_eq!(
        ends(&evaluate(true)),
        [
            ("lower".into(), false),
            ("lower".into(), true),
            ("upper".into(), false),
            ("upper".into(), true),
        ]
    );
    // The strip's parameters are declared together.
    let evaluation = check_tactile(
        model(),
        "flight",
        stairs(),
        Strips::default(),
        vec![("tactile_objects", selector(kind("tactile")))],
    );
    assert_eq!(
        unevaluated(&evaluation),
        [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
    );
}

/// A clear width and the obstacles leaving it.
type Narrowing = (f64, Vec<ObjectId>);

/// Clear widths per subject and stretch: the width each set of obstacles
/// leaves; the walking surface's 1.2 m where no requested set applies.
#[derive(Default)]
struct Narrowed {
    stairs: Stairs,
    widths: BTreeMap<(ObjectId, WalkingStretch), Vec<Narrowing>>,
    /// Landing clear widths per subject and end: the carrier, the width and
    /// the obstacles reaching its lower and higher side.
    landings: BTreeMap<(ObjectId, WalkingEnd), StatedClearLanding>,
}

/// A landing's carrier, clear width and the obstacles bounding its sides.
type StatedClearLanding = (ObjectId, f64, Vec<ObjectId>, Vec<ObjectId>);

impl Narrowed {
    fn width(mut self, subject: &str, stretch: WalkingStretch, width: f64, by: &[&str]) -> Self {
        self.widths
            .entry((id(subject), stretch))
            .or_default()
            .push((width, by.iter().map(|local| id(local)).collect()));
        self
    }

    fn landing(
        mut self,
        subject: &str,
        end: WalkingEnd,
        (carrier, width): (&str, f64),
        (low, high): (&[&str], &[&str]),
    ) -> Self {
        let ids = |locals: &[&str]| locals.iter().map(|local| id(local)).collect();
        self.landings.insert(
            (id(subject), end),
            (id(carrier), width, ids(low), ids(high)),
        );
        self
    }
}

impl WalkingSurfaceService for Narrowed {
    fn measure_tread_flight(
        &self,
        request: &TreadFlightRequest,
    ) -> Result<TreadFlight, WalkingSurfaceError> {
        self.stairs.measure_tread_flight(request)
    }

    fn measure_sloped_runs(&self, object: &ObjectId) -> Result<SlopedSurface, WalkingSurfaceError> {
        self.stairs.measure_sloped_runs(object)
    }

    fn measure_headroom(&self, request: &HeadroomRequest) -> Result<Headroom, WalkingSurfaceError> {
        self.stairs.measure_headroom(request)
    }

    fn measure_clear_width(
        &self,
        request: &ClearWidthRequest,
    ) -> Result<ClearWidthEvidence, WalkingSurfaceError> {
        let (width, governing) = self
            .widths
            .get(&(request.subject().clone(), request.stretch()))
            .into_iter()
            .flatten()
            .filter(|(_, by)| by.iter().all(|object| request.obstacles().contains(object)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .cloned()
            .unwrap_or((1.2, vec![]));
        ClearWidthEvidence::try_new(
            request.clone(),
            MeasuredInterval::try_new(width - 1e-9, width + 1e-9)?,
            governing,
            Evidence {
                source: source(),
                locator: format!("clear-width:{}", request.subject().local_id),
                exact: false,
                witness: None,
                place: None,
            },
        )
    }

    /// Landings stated per end, found only when their carrier is requested,
    /// bounded by the requested obstacles stated for each side.
    fn measure_landing_clear_width(
        &self,
        request: &LandingClearWidthRequest,
    ) -> Result<LandingClearWidthEvidence, WalkingSurfaceError> {
        let landing = request.landing();
        let found = self
            .landings
            .get(&(landing.subject().clone(), landing.end()))
            .filter(|(carrier, ..)| landing.candidates().contains(carrier))
            .map(|(carrier, width, low, high)| {
                let requested = |objects: &Vec<ObjectId>| -> Vec<ObjectId> {
                    objects
                        .iter()
                        .filter(|object| request.obstacles().contains(object))
                        .cloned()
                        .collect()
                };
                let (low, high) = (requested(low), requested(high));
                let governing = low.iter().chain(&high).cloned().collect();
                LandingClearWidth::new(
                    carrier.clone(),
                    MeasuredInterval::try_new(width - 1e-9, width + 1e-9).unwrap(),
                    governing,
                    (low, high),
                )
            });
        LandingClearWidthEvidence::try_new(
            request.clone(),
            found,
            Evidence {
                source: source(),
                locator: format!("landing-clear-width:{}", request.subject().local_id),
                exact: false,
                witness: None,
                place: None,
            },
        )
    }
}

fn check_clear(
    stairs: Narrowed,
    capability: &dyn axioval_engine::RuleCapability,
    selected: &str,
    parameters: Vec<(&str, ParameterValue)>,
) -> CapabilityEvaluation {
    let id = if selected == "ramp" { RAMP } else { STAIR };
    let stairs = Arc::new(stairs);
    let register = move |services: &mut axioval_engine::ServiceRegistry| {
        services
            .register(WalkingSurfaceServiceHandle::new(stairs.clone()))
            .unwrap();
    };
    let model = model().object("wall", "wall");
    if selected == "ramp" {
        return held(
            model,
            &RampGeometryCheck,
            &rule(id, kind(selected), parameters),
            register,
        );
    }
    let _ = capability;
    held(
        model,
        &StairGeometryCheck,
        &rule(id, kind(selected), parameters),
        register,
    )
}

fn clear_parameters(minimum: f64) -> Vec<(&'static str, ParameterValue)> {
    vec![
        ("clear_width_minimum", metres(minimum)),
        ("clear_width_obstacles", selector(kind("railing"))),
        ("clear_width_band_from", metres(0.5)),
        ("clear_width_band_to", metres(1.5)),
    ]
}

/// A 1.2 m flight with 0.1 m rails inside both sides fails a 1.1 m clear
/// width; its walking surface alone would not.
#[test]
fn a_flight_narrowed_by_its_rails_fails_its_clear_width() {
    let narrowed = || {
        Narrowed {
            stairs: stairs(),
            ..Narrowed::default()
        }
        .width(
            "regular",
            WalkingStretch::Flight,
            1.0,
            &["left_rail", "low_rail"],
        )
        .width("gentle", WalkingStretch::Run(1), 1.3, &["ramp_rail"])
    };
    let evaluation = check_clear(
        narrowed(),
        &StairGeometryCheck,
        "flight",
        clear_parameters(1.1),
    );
    let (left, low) = (id("left_rail"), id("low_rail"));
    assert_eq!(
        findings(&evaluation),
        [(
            "regular".into(),
            format!(
                "the clear width of the flight 0.5 m to 1.5 m above its pitch line is 1 m beside \
                 {left} and {low}; at least 1.1 m required"
            )
        )]
    );
    assert_eq!(evaluation.findings()[0].related, [left, low]);
    // A ramp's runs are judged one by one.
    let evaluation = check_clear(
        narrowed(),
        &RampGeometryCheck,
        "ramp",
        clear_parameters(1.4),
    );
    let found = findings(&evaluation);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found[0]
            .1
            .starts_with("the clear width of run 1 of 2 0.5 m to 1.5 m")
    );
    assert!(found[1].1.contains("is 1.3 m beside"), "{found:?}");
    // The band's bottom lies below its top, and the four come together.
    for parameters in [
        vec![
            ("clear_width_minimum", metres(1.1)),
            ("clear_width_obstacles", selector(kind("railing"))),
        ],
        {
            let mut parameters = clear_parameters(1.1);
            parameters.push(("clear_width_band_to", metres(0.4)));
            parameters
                .retain(|(name, value)| *name != "clear_width_band_to" || *value == metres(0.4));
            parameters
        },
    ] {
        let evaluation = check_clear(narrowed(), &StairGeometryCheck, "flight", parameters);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

fn landing_clear_parameters(landing: f64, total: f64) -> Vec<(&'static str, ParameterValue)> {
    let mut parameters = clear_parameters(1.1);
    parameters.extend([
        ("landing_clear_width_minimum", metres(landing)),
        ("total_clear_width_minimum", metres(total)),
        ("landing_objects", slabs()),
    ]);
    parameters
}

/// A 1.2 m flight arriving at a landing 1 m wide between its rails fails a
/// 1.1 m landing minimum and a 1.1 m total, and passes a 1.1 m flight
/// minimum.
#[test]
fn a_narrow_landing_fails_its_own_and_the_total_clear_width() {
    let narrowed = |high: &'static [&'static str]| {
        Narrowed {
            stairs: stairs(),
            ..Narrowed::default()
        }
        .landing(
            "regular",
            WalkingEnd::FlightTop,
            ("slab", 1.0),
            (&["left_rail"], high),
        )
    };
    let evaluation = check_clear(
        narrowed(&["low_rail"]),
        &StairGeometryCheck,
        "flight",
        landing_clear_parameters(1.1, 1.1),
    );
    let (left, low) = (id("left_rail"), id("low_rail"));
    assert_eq!(
        findings(&evaluation),
        [
            (
                "regular".into(),
                format!(
                    "the clear width of the landing at the top of the flight 0.5 m to 1.5 m \
                     above its level is 1 m beside {left} and {low}; at least 1.1 m required"
                )
            ),
            (
                "regular".into(),
                "the least clear width of the flight and its landings is 1 m, at the landing at \
                 the top of the flight; at least 1.1 m required"
                    .into()
            ),
        ]
    );
    // The fixture's winder is never measured.
    assert_eq!(
        unevaluated(&evaluation),
        [("winder".into(), NotEvaluatedReason::IncompleteEvidence)]
    );
    // The flight alone is wide enough.
    let evaluation = check_clear(
        narrowed(&["low_rail"]),
        &StairGeometryCheck,
        "flight",
        clear_parameters(1.1),
    );
    assert!(findings(&evaluation).is_empty());
    // A landing a side of which nothing selected bounds is not evaluated;
    // its total is not decided either.
    let evaluation = check_clear(
        narrowed(&[]),
        &StairGeometryCheck,
        "flight",
        landing_clear_parameters(0.9, 0.9),
    );
    assert!(findings(&evaluation).is_empty());
    let open = evaluation
        .not_evaluated_outcomes()
        .iter()
        .filter(|outcome| outcome.object_id() == Some(&id("regular")))
        .map(|outcome| outcome.message().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(open.len(), 2, "{open:?}");
    assert!(
        open[0].starts_with(
            "no selected obstacle bounds the left side of the landing at the top of the flight"
        ),
        "{open:?}"
    );
    assert!(open[1].contains("but a width may be narrower"), "{open:?}");
    // The landing minimum needs landing_objects and a clear-width band.
    for parameters in [
        {
            let mut parameters = landing_clear_parameters(1.1, 1.1);
            parameters.retain(|(name, _)| *name != "landing_objects");
            parameters
        },
        vec![
            ("landing_clear_width_minimum", metres(1.1)),
            ("landing_objects", slabs()),
        ],
        {
            let mut parameters = landing_clear_parameters(1.1, 1.1);
            parameters.push(("landing_clear_width_minimum", metres(-1.0)));
            parameters.retain(|(name, value)| {
                *name != "landing_clear_width_minimum" || *value == metres(-1.0)
            });
            parameters
        },
    ] {
        let evaluation = check_clear(narrowed(&[]), &StairGeometryCheck, "flight", parameters);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

/// In whole-stair mode the total is the least over the stair's flights
/// and the landings between them, reported on the stair.
#[test]
fn a_stairs_least_clear_width_includes_its_intermediate_landing() {
    let narrowed = Narrowed {
        stairs: two_flight_stairs(),
        ..Narrowed::default()
    }
    .landing(
        "lower",
        WalkingEnd::FlightTop,
        ("landing", 1.0),
        (&["r3"], &["l1"]),
    );
    let mut parameters = whole_parameters(vec![
        ("clear_width_obstacles", selector(kind("railing"))),
        ("clear_width_band_from", metres(0.5)),
        ("clear_width_band_to", metres(1.5)),
        ("total_clear_width_minimum", metres(1.1)),
        ("landing_objects", slabs()),
    ]);
    parameters.push(("landing_objects", slabs()));
    parameters.dedup_by(|a, b| a.0 == b.0);
    let evaluation = held(
        two_flights(),
        &StairGeometryCheck,
        &rule(STAIR, kind("stair"), parameters),
        |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(narrowed)))
                .unwrap();
        },
    );
    assert_eq!(
        findings(&evaluation),
        [(
            "stair".into(),
            format!(
                "the least clear width of the stair's flights and the landings between them is \
                 1 m, at the landing at the top of flight {}; at least 1.1 m required",
                id("lower")
            )
        )]
    );
    assert!(evaluation.findings()[0].related.contains(&id("lower")));
}

fn check_ramps_near(
    stairs: Stairs,
    proximity: impl ProximityService,
    parameters: Vec<(&str, ParameterValue)>,
) -> CapabilityEvaluation {
    let (stairs, proximity) = (Arc::new(stairs), Arc::new(proximity));
    held(
        model(),
        &RampGeometryCheck,
        &rule(RAMP, kind("ramp"), parameters),
        move |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(stairs.clone()))
                .unwrap();
            services
                .register(ProximityServiceHandle::new(proximity.clone()))
                .unwrap();
        },
    )
}

/// Ramp `gentle`'s two runs (x 0 to 6 and 7.5 to 13.5, a landing between)
/// with rail `lower_piece` along the left of the first and `upper_piece`
/// along the left of the second.
fn ramp_in_pieces() -> Stairs {
    stairs()
        .rail(
            "gentle",
            WalkingStretch::Run(0),
            "lower_piece",
            rail((1.55, 1.6), (-0.3, 6.3), (0.9, 0.9), LEVEL),
        )
        .rail(
            "gentle",
            WalkingStretch::Run(1),
            "upper_piece",
            rail((1.55, 1.6), (7.2, 13.8), (0.9, 0.9), LEVEL),
        )
}

fn continuity_parameters(tolerance: f64) -> Vec<(&'static str, ParameterValue)> {
    handrail_parameters(vec![
        ("check_continuous_handrails", boolean(true)),
        ("handrail_continuity_tolerance", metres(tolerance)),
    ])
}

/// Distances in space from an interval per pair, measured on a
/// tessellation; nothing has a box.
#[derive(Default)]
struct Measured(BTreeMap<(String, String), (f64, f64)>);

impl ProximityService for Measured {
    fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        Err(ProximityError::Unavailable)
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        Err(ProximityError::Unavailable)
    }

    fn measure_distance(
        &self,
        request: &ProximityRequest,
    ) -> Result<ProjectedDistanceEvidence, ProximityError> {
        let (a, b) = (
            request.subject().local_id.clone(),
            request.counterpart().local_id.clone(),
        );
        let (lower, upper) = self
            .0
            .get(&(a.clone(), b.clone()))
            .or_else(|| self.0.get(&(b.clone(), a.clone())))
            .copied()
            .unwrap_or((5.0, 5.0));
        ProjectedDistanceEvidence::try_new(
            request.clone(),
            lower,
            upper,
            GeometryFidelity::tessellated(0.01)?,
            Evidence {
                source: source(),
                locator: format!("distance:{a}:{b}"),
                exact: false,
                witness: None,
                place: None,
            },
        )
        .and_then(common::beside)
    }
}

/// Rails stopping 0.4 m short of each other on a ramp's landing are a
/// finding with a 0.1 m tolerance; joined rails pass; a gap straddling the
/// tolerance is not evaluated.
#[test]
fn a_ramps_rails_must_continue_across_its_landings() {
    let evaluation = check_ramps_near(
        ramp_in_pieces(),
        Rails::default().apart("lower_piece", "upper_piece", 0.4),
        continuity_parameters(0.1),
    );
    let (lower, upper) = (id("lower_piece"), id("upper_piece"));
    assert_eq!(
        findings(&evaluation),
        [(
            "gentle".into(),
            format!(
                "the handrail along the left side stops at the landing between run 1 of 2 and \
                 run 2 of 2: {lower} and {upper} are not joined by selected rails within 0.1 m \
                 of each other"
            )
        )]
    );
    assert_eq!(evaluation.findings()[0].related, [lower, upper]);
    assert!(
        unevaluated(&evaluation)
            .iter()
            .all(|(object, _)| object != "gentle"),
        "{:?}",
        evaluation.not_evaluated_outcomes()
    );
    // Within the tolerance, or joined by a rail along the landing, they
    // continue.
    for rails in [
        Rails::default().apart("lower_piece", "upper_piece", 0.05),
        Rails::default()
            .apart("lower_piece", "ramp_rail", 0.0)
            .apart("ramp_rail", "upper_piece", 0.0),
    ] {
        let evaluation = check_ramps_near(ramp_in_pieces(), rails, continuity_parameters(0.1));
        assert!(
            findings(&evaluation).is_empty(),
            "{:?}",
            findings(&evaluation)
        );
        assert!(
            unevaluated(&evaluation)
                .iter()
                .all(|(object, _)| object != "gentle"),
            "{:?}",
            evaluation.not_evaluated_outcomes()
        );
    }
    // A tessellated gap between 0.05 and 0.2 m straddles 0.1 m.
    let mut straddling = Measured::default();
    straddling
        .0
        .insert(("lower_piece".into(), "upper_piece".into()), (0.05, 0.2));
    let evaluation = check_ramps_near(ramp_in_pieces(), straddling, continuity_parameters(0.1));
    assert!(
        findings(&evaluation).is_empty(),
        "{:?}",
        findings(&evaluation)
    );
    let open: Vec<&str> = evaluation
        .not_evaluated_outcomes()
        .iter()
        .filter(|outcome| outcome.object_id() == Some(&id("gentle")))
        .map(axioval_engine::CapabilityNotEvaluated::message)
        .collect();
    assert_eq!(open.len(), 1, "{open:?}");
    assert!(
        open[0].starts_with("the handrail along the left side may stop at the landing between"),
        "{open:?}"
    );
    // The tolerance needs the check, and the check the handrail parameters.
    for parameters in [
        handrail_parameters(vec![
            ("handrail_height_minimum", metres(0.8)),
            ("handrail_continuity_tolerance", metres(0.1)),
        ]),
        vec![("check_continuous_handrails", boolean(true))],
        continuity_parameters(-0.1),
    ] {
        let evaluation = check_ramps_near(ramp_in_pieces(), Rails::default(), parameters);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

/// Plan overlaps per pair (`(0, 0)` overlapping, infinite apart, anything
/// between open on a tessellation) and distances in space per pair, 5 m
/// unless stated; nothing has a box.
#[derive(Default)]
struct Footprints {
    plan: BTreeMap<(String, String), (f64, f64)>,
    space: BTreeMap<(String, String), f64>,
}

impl Footprints {
    fn plan(mut self, a: &str, b: &str, overlap: (f64, f64)) -> Self {
        self.plan.insert((a.into(), b.into()), overlap);
        self.plan.insert((b.into(), a.into()), overlap);
        self
    }

    fn touching(mut self, a: &str, b: &str) -> Self {
        self.space.insert((a.into(), b.into()), 0.0);
        self.space.insert((b.into(), a.into()), 0.0);
        self
    }
}

impl ProximityService for Footprints {
    fn bounds(&self, _: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        Err(ProximityError::Unavailable)
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        Err(ProximityError::Unavailable)
    }

    fn measure_distance(
        &self,
        request: &ProximityRequest,
    ) -> Result<ProjectedDistanceEvidence, ProximityError> {
        let pair = (
            request.subject().local_id.clone(),
            request.counterpart().local_id.clone(),
        );
        let (lower, upper) = if request.projection() == ProximityProjection::PlanOverlap {
            self.plan
                .get(&pair)
                .copied()
                .unwrap_or((f64::INFINITY, f64::INFINITY))
        } else {
            let distance = self.space.get(&pair).copied().unwrap_or(5.0);
            (distance, distance)
        };
        #[allow(clippy::float_cmp)]
        let exact = lower == upper;
        let fidelity = if exact {
            GeometryFidelity::Exact
        } else {
            GeometryFidelity::tessellated(0.01)?
        };
        ProjectedDistanceEvidence::try_new(
            request.clone(),
            lower,
            upper,
            fidelity,
            Evidence {
                source: source(),
                locator: format!("distance:{}:{}", pair.0, pair.1),
                exact,
                witness: None,
                place: None,
            },
        )
        .and_then(common::beside)
    }
}

/// Ramp `gentle` with rail `ramp_rail` along its first run and
/// `upper_piece` along its second; `lower_piece` is a separate piece only
/// touching `ramp_rail`.
fn railed_ramp() -> Stairs {
    stairs()
        .rail(
            "gentle",
            WalkingStretch::Run(0),
            "ramp_rail",
            rail((1.55, 1.6), (-0.3, 6.0), (0.9, 0.9), LEVEL),
        )
        .rail(
            "gentle",
            WalkingStretch::Run(1),
            "upper_piece",
            rail((1.55, 1.6), (7.5, 13.8), (0.9, 0.9), LEVEL),
        )
}

fn obstruction_parameters() -> Vec<(&'static str, ParameterValue)> {
    handrail_parameters(vec![
        ("check_rails_obstruction", boolean(true)),
        ("accessible_surface_selector", selector(kind("space"))),
    ])
}

/// A rail extension reaching into a selected path is a finding; one
/// turning beside it passes; an overlap a tessellation leaves open is not
/// evaluated.
#[test]
fn ramp_rails_reaching_over_an_accessible_surface_are_found() {
    let outcomes = |footprints: Footprints| {
        let evaluation = check_ramps_near(railed_ramp(), footprints, obstruction_parameters());
        let open: Vec<String> = evaluation
            .not_evaluated_outcomes()
            .iter()
            .filter(|outcome| outcome.object_id() == Some(&id("gentle")))
            .map(|outcome| outcome.message().to_owned())
            .collect();
        (findings(&evaluation), open, evaluation)
    };
    let (rail, hall) = (id("ramp_rail"), id("hall"));
    // The rail's extension reaches 0.3 m into the hall's path.
    let (found, open, evaluation) =
        outcomes(Footprints::default().plan("ramp_rail", "hall", (0.0, 0.0)));
    assert_eq!(
        found,
        [(
            "gentle".into(),
            format!(
                "handrail {rail} of the ramp reaches over the accessible surface {hall} in plan"
            )
        )]
    );
    assert_eq!(
        evaluation.findings()[0].related,
        [hall.clone(), rail.clone()]
    );
    assert!(open.is_empty(), "{open:?}");
    // A rail turning along the wall beside the path stays out of it.
    let (found, open, _) = outcomes(Footprints::default());
    assert!(found.is_empty() && open.is_empty(), "{found:?} {open:?}");
    // A separate extension piece joined to the ramp's rail counts too.
    let (found, _, _) = outcomes(
        Footprints::default()
            .touching("ramp_rail", "lower_piece")
            .plan("lower_piece", "hall", (0.0, 0.0)),
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .1
            .starts_with(&format!("handrail {}", id("lower_piece")))
    );
    // A tessellated overlap straddling zero is not evaluated.
    let (found, open, _) =
        outcomes(Footprints::default().plan("ramp_rail", "hall", (0.0, f64::INFINITY)));
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(open.len(), 1, "{open:?}");
    assert!(open[0].starts_with(&format!("whether handrail {rail} of the ramp reaches over")));
    // The selector and the check come together, with the rail parameters.
    for parameters in [
        handrail_parameters(vec![("check_rails_obstruction", boolean(true))]),
        vec![
            ("check_rails_obstruction", boolean(true)),
            ("accessible_surface_selector", selector(kind("space"))),
        ],
        handrail_parameters(vec![
            ("handrail_height_minimum", metres(0.8)),
            ("accessible_surface_selector", selector(kind("space"))),
        ]),
    ] {
        let evaluation = check_ramps_near(railed_ramp(), Footprints::default(), parameters);
        assert_eq!(
            unevaluated(&evaluation),
            [("-".into(), NotEvaluatedReason::InvalidDeclaration)]
        );
    }
}

#[test]
fn computed_bounds_judge_as_the_literals_they_compute() {
    let literal = check_stairs(
        model(),
        stairs(),
        vec![
            ("maximum_risers", ParameterValue::Integer { value: 3 }),
            ("maximum_rise", metres(0.6)),
        ],
    );
    let computed = check_stairs(
        model(),
        stairs(),
        vec![
            (
                "maximum_risers",
                common::expression(serde_json::json!({"kind": "add",
                    "left": {"kind": "literal", "value": {"type": "integer", "value": 1}},
                    "right": {"kind": "literal", "value": {"type": "integer", "value": 2}}})),
            ),
            (
                "maximum_rise",
                common::expression(serde_json::json!({"kind": "literal",
                    "value": {"type": "quantity", "value": 600.0, "unit": "mm"}})),
            ),
        ],
    );
    assert_eq!(findings(&computed), findings(&literal));
    assert_eq!(findings(&computed).len(), findings(&literal).len());
    assert!(!findings(&computed).is_empty());
}

/// The measured clearances read what `stair-geometry` and `ramp-geometry`
/// judge: headroom under the lowest obstacle, the clearance over the floor
/// below, and the narrowest clear width, on the same fixtures.
#[test]
fn measured_clearances_reproduce_the_capabilities_measurements() {
    use axioval_engine::{
        PropertyResolution, ServiceRegistry, WalkingSurfaceService, measured_value,
    };
    let project = model().project();
    let measured = |service: Arc<dyn WalkingSurfaceService>, object: &str, name: &str| {
        let mut services = ServiceRegistry::new();
        services
            .register(WalkingSurfaceServiceHandle::new(service))
            .unwrap();
        match measured_value(&services, &project, &id(object), name).unwrap() {
            PropertyResolution::Present(resolved) => match resolved.property().value() {
                PropertyValue::Measured { lower, upper, .. } => Some((*lower, *upper)),
                other => panic!("{object} {name}: {other:?}"),
            },
            PropertyResolution::Absent(_) => None,
        }
    };
    let near = |value: Option<(f64, f64)>, expected: f64| {
        value.is_some_and(|(lower, upper)| lower <= expected && expected <= upper)
    };
    let surfaces: Arc<dyn WalkingSurfaceService> = Arc::new(
        stairs()
            .above("regular", "beam", 1.95)
            .above("regular", "duct", 2.3)
            .above("irregular", "duct", 2.3)
            .below("regular", "hall", 1.5)
            .below("irregular", "hall", 2.4),
    );
    let read = |object: &str, name: &str| measured(surfaces.clone(), object, name);
    assert!(near(read("regular", "headroom;obstacles=beam"), 1.95));
    assert!(near(read("irregular", "headroom;obstacles=beam"), 2.3));
    assert_eq!(read("winder", "headroom;obstacles=beam"), None);
    assert!(near(read("regular", "clearance_below;spaces=space"), 1.5));
    assert!(near(read("irregular", "clearance_below;spaces=space"), 2.4));
    let narrowed: Arc<dyn WalkingSurfaceService> = Arc::new(
        Narrowed {
            stairs: stairs(),
            ..Narrowed::default()
        }
        .width(
            "regular",
            WalkingStretch::Flight,
            1.0,
            &["left_rail", "low_rail"],
        )
        .width("gentle", WalkingStretch::Run(1), 1.3, &["ramp_rail"]),
    );
    let width = "clear_width;obstacles=railing;band_from=0.5;band_to=1.5";
    assert!(near(measured(narrowed.clone(), "regular", width), 1.0));
    // A ramp's least over its runs: run 0 is 1.2 m clear, run 1 1.3 m.
    let runs = format!("{width};along=runs");
    assert!(near(measured(narrowed, "gentle", &runs), 1.2));
}

/// Measured on a tessellated flight, every value and member is inexact,
/// even a width the tessellation states as a point and a flag of whether
/// it turns; on an exact flight they are exact.
#[test]
fn a_tessellated_flight_measures_inexactly() {
    use axioval_engine::{CapabilityRegistry, ServiceRegistry, measured_members};
    let project = model().project();
    for (margin, exact) in [(0.001, false), (0.0, true)] {
        let mut services = ServiceRegistry::new();
        services
            .register(WalkingSurfaceServiceHandle::new(Arc::new(
                Stairs::default().flight(flight("regular", &[0.17; 4], margin)),
            )))
            .unwrap();
        for (name, expected) in [
            ("flight_width", 1.2),
            ("flight_rise", 0.68),
            ("walking_line_turns", 0.0),
        ] {
            let ((lower, upper), cited) =
                common::measured_cited(&services, &project, &id("regular"), name)
                    .unwrap()
                    .unwrap();
            assert!(
                lower <= expected + 1e-9 && expected - 1e-9 <= upper,
                "{name}: {lower}..{upper}"
            );
            assert_eq!(cited, exact, "{name} at margin {margin}");
        }
        axioval_rules::register_builtins(CapabilityRegistry::new())
            .unwrap()
            .install_measured(&mut services, &project);
        let steps = measured_members(&services, &id("regular"), "steps").unwrap();
        assert_eq!(steps.len(), 4);
        assert!(steps.iter().all(|step| step.exact == exact));
    }
}

/// A ramp measured from a tessellation counts its runs inexactly, and an
/// exact one exactly: the evidence is the service's, never inferred from
/// the count.
#[test]
fn a_tessellated_ramps_items_measure_inexactly() {
    use axioval_engine::{CapabilityRegistry, ServiceRegistry};
    let project = model().project();
    for (margin, exact) in [(0.001, false), (0.0, true)] {
        let run = SlopedRun::try_new(
            x(),
            around(0.0, margin),
            around(0.5, margin),
            around(0.0, margin),
            around(6.0, margin),
        )
        .unwrap();
        let evidence = Evidence {
            source: source(),
            locator: "sloped-runs:gentle".into(),
            exact,
            witness: None,
            place: None,
        };
        let surface = SlopedSurface::try_new(id("gentle"), vec![run], evidence).unwrap();
        let mut services = ServiceRegistry::new();
        services
            .register(WalkingSurfaceServiceHandle::new(Arc::new(
                Stairs::default().ramp(surface),
            )))
            .unwrap();
        axioval_rules::register_builtins(CapabilityRegistry::new())
            .unwrap()
            .install_measured(&mut services, &project);
        let ((lower, upper), cited) =
            common::measured_cited(&services, &project, &id("gentle"), "run_count")
                .unwrap()
                .unwrap();
        assert_eq!((lower, upper), (1.0, 1.0));
        assert_eq!(cited, exact, "run_count at margin {margin}");
    }
}

/// A handrail that may reach over the middle or lie wholly in either half
/// cannot be placed: its sides, its place among the pieces and the gap
/// after it are undecided, never false or none. One surely over the middle
/// runs along neither side.
#[test]
fn an_unplaceable_handrail_is_undecided() {
    use axioval_engine::{CapabilityRegistry, MemberValue, ServiceRegistry, measured_members};
    let project = model()
        .object("middle_rail", "railing")
        .object("wide_rail", "railing")
        .project();
    let interval = |(lower, upper): (f64, f64)| ElevationInterval::try_new(lower, upper).unwrap();
    // The flight's sides lie at 0 and 1.2 m across, its middle at 0.6 m.
    let across = |left: (f64, f64), right: (f64, f64)| {
        RailMeasurement::try_new(
            (point(0.0), point(0.84)),
            (interval(left), interval(right)),
            MeasuredInterval::try_new(0.9, 0.9).unwrap(),
            MeasuredInterval::try_new(0.9, 0.9).unwrap(),
        )
        .unwrap()
    };
    let surfaces = stairs()
        .rail(
            "regular",
            WalkingStretch::Flight,
            "middle_rail",
            across((0.5, 0.5), (0.55, 0.65)),
        )
        .rail(
            "regular",
            WalkingStretch::Flight,
            "wide_rail",
            across((0.4, 0.4), (0.8, 0.8)),
        );
    let mut services = ServiceRegistry::new();
    services
        .register(WalkingSurfaceServiceHandle::new(Arc::new(surfaces)))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let members = measured_members(
        &services,
        &id("regular"),
        "handrails;rails=railing;reach_across=0.2;reach_above=1.5",
    )
    .unwrap();
    assert_eq!(members.len(), 2);
    let placing = [
        "left",
        "right",
        "first_on_side",
        "last_on_side",
        "gap_after",
    ];
    // `middle_rail` reaches from 0.5 m to somewhere between 0.55 and
    // 0.65 m: perhaps wholly right of the middle, perhaps over it.
    for field in placing {
        assert!(
            matches!(members[0].fields[field], MemberValue::Undecided { .. }),
            "middle_rail {field}: {:?}",
            members[0].fields[field]
        );
    }
    // `wide_rail` surely spans the middle.
    for field in &placing[..4] {
        assert!(
            matches!(
                members[1].fields[field],
                MemberValue::Truth { value: false, .. }
            ),
            "wide_rail {field}: {:?}",
            members[1].fields[field]
        );
    }
    assert!(matches!(
        members[1].fields["gap_after"],
        MemberValue::Measured(axioval_engine::Measurement::Absent { .. })
    ));
}

/// Each `stair-geometry` and `ramp-geometry` check rewritten as an
/// expression over the measured steps, runs, rise, width and landings
/// flags and leaves open the same objects as the capability on its own
/// fixtures. Measured values are rounded to a micrometre, where the
/// capability allows a few units in the last place.
#[allow(clippy::needless_pass_by_value, clippy::too_many_lines)]
mod as_expressions {
    use std::collections::BTreeSet;

    use axioval_engine::RuleCapability;
    use axioval_rules::ExpressionRequirement;
    use serde_json::{Value, json};

    use super::*;

    fn field(name: &str) -> Value {
        json!({"kind": "property", "propertySet": "axioval:member", "property": name})
    }

    fn measured(name: &str) -> Value {
        json!({"kind": "property", "propertySet": "axioval:measured", "property": name})
    }

    fn quantity(value: f64, unit: &str) -> Value {
        json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": unit}})
    }

    fn m(value: f64) -> Value {
        quantity(value, "m")
    }

    fn plain(value: f64) -> Value {
        json!({"kind": "literal", "value": {"type": "number", "value": value}})
    }

    fn rounded(operand: Value, step: Value) -> Value {
        json!({"kind": "round", "operand": operand, "step": step})
    }

    fn mm(operand: Value) -> Value {
        rounded(operand, m(1e-6))
    }

    fn compare(operator: &str, left: Value, right: Value) -> Value {
        json!({"kind": "compare", "operator": operator, "left": left, "right": right})
    }

    fn at_most(left: Value, right: Value) -> Value {
        compare("lessThanOrEquals", left, right)
    }

    fn at_least(left: Value, right: Value) -> Value {
        compare("greaterThanOrEquals", left, right)
    }

    /// Holds where `test` of `value` does, and where `value` is `null`.
    fn unless_null(value: &Value, test: Value) -> Value {
        json!({"kind": "implies", "antecedent": {"kind": "isDefined", "operand": value},
            "consequent": test})
    }

    fn over(function: &str, list: &str, value: Option<Value>) -> Value {
        let mut aggregate = json!({"kind": "aggregate", "function": function,
            "over": {"kind": "measured", "name": list}});
        if let Some(value) = value {
            aggregate["value"] = value;
        }
        aggregate
    }

    /// The flagged and the open objects of an evaluation.
    fn verdicts(evaluation: &CapabilityEvaluation) -> (BTreeSet<String>, BTreeSet<String>) {
        let flagged = findings(evaluation)
            .into_iter()
            .map(|(object, _)| object)
            .collect();
        let open = unevaluated(evaluation)
            .into_iter()
            .map(|(object, _)| object)
            .collect();
        (flagged, open)
    }

    /// Checks that `requirement` over the objects of `kind` reaches the
    /// capability's verdicts under `parameters`, and returns them.
    fn parity(
        fixture: fn() -> Stairs,
        capability: (&dyn RuleCapability, &str, &str),
        parameters: Vec<(&str, ParameterValue)>,
        requirement: &Value,
    ) -> (BTreeSet<String>, BTreeSet<String>) {
        let (check, id, of) = capability;
        let register = |services: &mut axioval_engine::ServiceRegistry| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(fixture())))
                .unwrap();
        };
        let evaluated = model().evaluate_measured(check, &rule(id, kind(of), parameters), register);
        let expected = verdicts(&evaluated);
        let rule = rule(
            "axioval:capability.expression",
            kind(of),
            vec![(
                "requirement",
                ParameterValue::Expression {
                    value: serde_json::from_value(requirement.clone()).unwrap(),
                },
            )],
        );
        let evaluation = model().evaluate_measured(&ExpressionRequirement, &rule, register);
        let parity = axioval_rules::parity::compare_evaluations(
            (id, &evaluated),
            ("expression", &evaluation),
        );
        assert!(parity.holds(), "{requirement}:\n{}", parity.diff());
        expected
    }

    fn stair(
        fixture: fn() -> Stairs,
        parameters: Vec<(&str, ParameterValue)>,
        requirement: &Value,
    ) -> (BTreeSet<String>, BTreeSet<String>) {
        parity(
            fixture,
            (&StairGeometryCheck, STAIR, "flight"),
            parameters,
            requirement,
        )
    }

    fn set(objects: &[&str]) -> BTreeSet<String> {
        objects.iter().map(|object| (*object).to_owned()).collect()
    }

    #[test]
    fn steps_risers_and_the_rise_reach_the_verdicts() {
        let riser = |test: Value| over("all", "steps", Some(test));
        let checks = [
            (
                vec![("riser_maximum", metres(0.19))],
                riser(at_most(mm(field("riser")), m(0.19))),
                set(&["irregular"]),
            ),
            (
                vec![
                    ("riser_minimum", metres(0.17)),
                    ("riser_maximum", metres(0.21)),
                ],
                riser(json!({"kind": "between", "operand": mm(field("riser")),
                    "low": m(0.17), "high": m(0.21)})),
                set(&[]),
            ),
            (
                vec![("going_minimum", metres(0.26))],
                riser(unless_null(
                    &field("going"),
                    at_least(mm(field("going")), m(0.26)),
                )),
                set(&[]),
            ),
            (
                vec![("going_minimum", metres(0.29))],
                riser(unless_null(
                    &field("going"),
                    at_least(mm(field("going")), m(0.29)),
                )),
                set(&["irregular", "regular"]),
            ),
            (
                vec![
                    ("step_length_minimum", metres(0.59)),
                    ("step_length_maximum", metres(0.65)),
                ],
                riser(unless_null(
                    &field("step_length"),
                    json!({"kind": "between",
                    "operand": mm(field("step_length")), "low": m(0.59), "high": m(0.65)}),
                )),
                set(&["irregular"]),
            ),
            (
                vec![("riser_tolerance", metres(0.005))],
                at_most(
                    mm(json!({"kind": "subtract",
                        "left": over("max", "steps", Some(field("riser"))),
                        "right": over("min", "steps", Some(field("riser")))})),
                    m(0.005),
                ),
                set(&["irregular"]),
            ),
            (
                vec![("maximum_risers", ParameterValue::Integer { value: 3 })],
                at_most(
                    over("count", "steps", None),
                    json!({"kind": "literal", "value": {"type": "integer", "value": 3}}),
                ),
                set(&["irregular", "regular"]),
            ),
            (
                vec![("maximum_rise", metres(0.7))],
                at_most(mm(measured("flight_rise")), m(0.7)),
                set(&["irregular"]),
            ),
        ];
        for (parameters, requirement, flagged) in checks {
            let (found, open) = stair(stairs, parameters, &requirement);
            assert_eq!(found, flagged, "{requirement}");
            // The flight in pieces is not measured either way.
            assert_eq!(open, set(&["winder"]), "{requirement}");
        }
    }

    fn narrow() -> Stairs {
        stairs()
            .flight(wide_flight("regular", &[0.17; 4], 0.0, 1.0))
            .landing("regular", WalkingEnd::FlightTop, "slab", Some((0.9, 1.0)))
            .landing(
                "regular",
                WalkingEnd::FlightBottom,
                "floor",
                Some((3.0, 4.0)),
            )
            .landing("irregular", WalkingEnd::FlightTop, "slab", Some((1.5, 1.5)))
    }

    #[test]
    fn widths_and_landings_reach_the_verdicts() {
        let (found, _) = stair(
            narrow,
            vec![("width_minimum", metres(1.1))],
            &at_least(mm(measured("flight_width")), m(1.1)),
        );
        assert_eq!(found, set(&["regular"]));
        let landing = |end: &str, size: &str| {
            let size = measured(&format!("landing_{size};landing=slab;end={end}"));
            unless_null(&size, at_least(mm(size.clone()), m(1.0)))
        };
        let (found, _) = stair(
            narrow,
            vec![
                ("landing_objects", slabs()),
                ("landing_depth_minimum", metres(1.0)),
                ("landing_width_minimum", metres(1.0)),
            ],
            &json!({"kind": "and", "operands": [
                landing("bottom", "depth"), landing("top", "depth"),
                landing("bottom", "width"), landing("top", "width")]}),
        );
        assert_eq!(found, set(&["regular"]));
    }

    fn turning() -> Stairs {
        stairs().parts("winder", winder())
    }

    #[test]
    fn winders_goings_along_a_line_and_open_risers_reach_the_verdicts() {
        let (found, open) = stair(
            turning,
            vec![("winder_angle_maximum", degrees(30.0))],
            &over(
                "all",
                "steps",
                Some(unless_null(
                    &field("winder_angle"),
                    at_most(field("winder_angle"), quantity(30.0, "deg")),
                )),
            ),
        );
        assert_eq!(found, set(&["winder"]));
        assert_eq!(open, set(&["irregular", "regular"]));
        let (found, _) = stair(
            turning,
            vec![
                ("going_minimum", metres(0.25)),
                ("walking_line_offset", metres(0.3)),
            ],
            &over(
                "all",
                "steps;walking_line_offset=0.3",
                Some(unless_null(
                    &field("going"),
                    at_least(mm(field("going")), m(0.25)),
                )),
            ),
        );
        assert_eq!(found, set(&["winder"]));
        let (found, open) = stair(
            || {
                use RiserClosure::{Closed, NotMeasured, Open};
                let closing = |risers: [RiserClosure; 4], object: &str| {
                    let mut parts = Parts::from(flight(object, &[0.17; 4], 0.0));
                    parts.treads = parts
                        .treads
                        .iter()
                        .zip(risers)
                        .map(|(tread, riser)| tread.with_riser_below(riser))
                        .collect();
                    parts
                };
                Stairs::default()
                    .parts("regular", closing([Closed, Open, Open, Closed], "regular"))
                    .parts(
                        "irregular",
                        closing([NotMeasured, Closed, Closed, Closed], "irregular"),
                    )
                    .parts("winder", closing([Closed; 4], "winder"))
            },
            vec![("forbid_open_risers", boolean(true))],
            &over("none", "steps", Some(field("open_riser"))),
        );
        assert_eq!(found, set(&["regular"]));
        assert_eq!(open, set(&["irregular"]));
    }

    fn ramp_parity(
        fixture: fn() -> Stairs,
        parameters: Vec<(&str, ParameterValue)>,
        requirement: &Value,
    ) -> (BTreeSet<String>, BTreeSet<String>) {
        parity(
            fixture,
            (&RampGeometryCheck, RAMP, "ramp"),
            parameters,
            requirement,
        )
    }

    #[test]
    fn ramp_runs_reach_the_verdicts() {
        let slope = || rounded(field("slope"), plain(1e-6));
        let row = |maximum: f64, (size, bound): (&str, f64)| {
            json!({"kind": "and", "operands": [
                at_most(slope(), plain(maximum)),
                at_most(mm(field(size)), m(bound))]})
        };
        let (found, open) = ramp_parity(
            stairs,
            vec![(
                "slope_limits",
                ParameterValue::Table {
                    value: vec![
                        limit(1.0 / 12.0, None, Some(0.5)),
                        limit(1.0 / 6.0, Some(2.0), None),
                    ],
                },
            )],
            &over(
                "all",
                "runs",
                Some(json!({"kind": "or", "operands": [
                    row(0.083_333, ("rise", 0.5)), row(0.166_667, ("length", 2.0))]})),
            ),
        );
        assert_eq!(found, set(&["steep"]));
        assert!(open.is_empty());
        let spread = |tolerance: f64| {
            at_most(
                rounded(
                    json!({"kind": "subtract",
                        "left": over("max", "runs", Some(field("slope"))),
                        "right": over("min", "runs", Some(field("slope")))}),
                    plain(1e-6),
                ),
                plain(tolerance),
            )
        };
        let (found, _) = ramp_parity(stairs, vec![("slope_tolerance", number(0.0))], &spread(0.0));
        assert!(found.is_empty());
        let (found, open) = ramp_parity(
            || Stairs::default().ramp(ramp("gentle", &[(0.5, 6.0), (0.5, 5.0)])),
            vec![("slope_tolerance", number(0.01))],
            &spread(0.01),
        );
        assert_eq!(found, set(&["gentle"]));
        assert_eq!(open, set(&["steep"]));
    }

    fn railed() -> Stairs {
        stairs()
            .rail(
                "regular",
                WalkingStretch::Flight,
                "left_rail",
                rail((1.25, 1.3), (-0.3, 1.14), (0.9, 0.9), LEVEL),
            )
            .rail(
                "regular",
                WalkingStretch::Flight,
                "low_rail",
                rail((-0.1, -0.05), (-0.1, 1.14), (0.75, 0.76), (None, Some(0.0))),
            )
            .rail(
                "irregular",
                WalkingStretch::Flight,
                "short_rail",
                rail(
                    (1.25, 1.3),
                    (-0.3, 1.14),
                    (0.9, 0.9),
                    (Some(0.0), Some(0.05)),
                ),
            )
    }

    #[test]
    fn handrail_heights_extensions_and_sides_reach_the_verdicts() {
        let list = "handrails;rails=railing;reach_across=0.2;reach_above=1.5;level_over=0.3";
        let rails = |function: &str, value: Value| over(function, list, Some(value));
        let and = |operands: Vec<Value>| json!({"kind": "and", "operands": operands});
        let (found, open) = stair(
            railed,
            handrail_parameters(vec![
                ("handrail_height_minimum", metres(0.8)),
                ("handrail_height_maximum", metres(1.0)),
            ]),
            &rails(
                "all",
                and(vec![
                    at_least(mm(field("height_lowest")), m(0.8)),
                    at_most(mm(field("height_highest")), m(1.0)),
                ]),
            ),
        );
        assert_eq!(found, set(&["regular"]));
        assert_eq!(open, set(&["winder"]));
        let level = |rise: &str| at_most(json!({"kind": "abs", "operand": field(rise)}), m(1e-6));
        let reaches = |piece: &str, extension: &str, rise: &str| {
            json!({"kind": "implies", "antecedent": field(piece), "consequent":
                and(vec![at_least(mm(field(extension)), m(0.3)), level(rise)])})
        };
        let (found, _) = stair(
            railed,
            handrail_parameters(vec![("handrail_extension_minimum", metres(0.3))]),
            &rails(
                "all",
                and(vec![
                    reaches("first_on_side", "extension_bottom", "bottom_rise"),
                    reaches("last_on_side", "extension_top", "top_rise"),
                ]),
            ),
        );
        assert_eq!(found, set(&["irregular", "regular"]));
        let (found, _) = stair(
            railed,
            handrail_parameters(vec![("handrail_sides", string("both"))]),
            &and(vec![
                rails("any", field("left")),
                rails("any", field("right")),
            ]),
        );
        assert_eq!(found, set(&["irregular"]));
    }

    fn overlapping() -> Stairs {
        in_pieces()
            .rail(
                "irregular",
                WalkingStretch::Flight,
                "lower_piece",
                rail((1.25, 1.3), (-0.3, 1.14), (0.9, 0.9), LEVEL),
            )
            .rail(
                "irregular",
                WalkingStretch::Flight,
                "upper_piece",
                rail((1.3, 1.35), (0.0, 0.84), (0.9, 0.9), (None, None)),
            )
    }

    #[test]
    fn gaps_between_handrail_pieces_reach_the_verdicts() {
        let gaps = |maximum: f64| {
            // `all` needs a member; a flight with no rail has no gap. The
            // last piece states no gap after it, `null`, which decides
            // nothing: the guard states that it leaves no gap.
            over(
                "none",
                "handrails;rails=railing;reach_across=0.2;reach_above=1.5",
                Some(and(vec![
                    defined(&field("gap_after")),
                    compare("greaterThan", mm(field("gap_after")), m(maximum)),
                ])),
            )
        };
        let parameters =
            |gap: f64| handrail_parameters(vec![("handrail_gap_maximum", metres(gap))]);
        let (found, open) = stair(overlapping, parameters(0.05), &gaps(0.05));
        assert_eq!(found, set(&["regular"]));
        assert_eq!(open, set(&["irregular", "winder"]));
        let (found, _) = stair(in_pieces, parameters(0.15), &gaps(0.15));
        assert!(found.is_empty());
    }

    /// The capability on `model` and its rewrite, both with `register`'s
    /// services, held to the parity harness; their verdicts.
    fn hold(
        model: &dyn Fn() -> Model,
        register: &dyn Fn(&mut axioval_engine::ServiceRegistry),
        (check, id, of): (&dyn RuleCapability, &str, &str),
        parameters: Vec<(&str, ParameterValue)>,
        requirement: &Value,
    ) -> (BTreeSet<String>, BTreeSet<String>) {
        let evaluated =
            model().evaluate_measured(check, &rule(id, kind(of), parameters), |services| {
                register(services);
            });
        let rewrite = rule(
            "axioval:capability.expression",
            kind(of),
            vec![(
                "requirement",
                ParameterValue::Expression {
                    value: serde_json::from_value(requirement.clone()).unwrap(),
                },
            )],
        );
        let rewritten = model().evaluate_measured(&ExpressionRequirement, &rewrite, register);
        // The capability reports each failed side, flight or strip, the
        // rewrite each object once (divergence D1).
        let parity = axioval_rules::parity::Parity::outcomes()
            .uncounted()
            .compare_evaluations((id, &evaluated), ("expression", &rewritten));
        assert!(parity.holds(), "{requirement}:\n{}", parity.diff());
        verdicts(&evaluated)
    }

    fn walking(stairs: impl Fn() -> Stairs) -> impl Fn(&mut axioval_engine::ServiceRegistry) {
        move |services| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(stairs())))
                .unwrap();
        }
    }

    const FLIGHTS: (&dyn RuleCapability, &str, &str) = (&StairGeometryCheck, STAIR, "flight");
    const RAMPS: (&dyn RuleCapability, &str, &str) = (&RampGeometryCheck, RAMP, "ramp");

    /// `name` is none: zero defects.
    fn none_counted(name: &str) -> Value {
        compare("equals", measured(name), plain(0.0))
    }

    fn defined(value: &Value) -> Value {
        json!({"kind": "isDefined", "operand": value})
    }

    /// The flight is measured: as the capability, the rewrite measures it
    /// before anything around it.
    fn measurable() -> Value {
        at_least(measured("flight_rise"), m(0.0))
    }

    fn and(operands: Vec<Value>) -> Value {
        json!({"kind": "and", "operands": operands})
    }

    #[test]
    fn headroom_above_and_below_reach_the_verdicts() {
        let above = || {
            stairs()
                .above("regular", "beam", 1.95)
                .above("regular", "duct", 2.3)
                .above("irregular", "duct", 2.3)
        };
        let headroom = measured("headroom;obstacles=beam");
        let (found, _) = hold(
            &model,
            &walking(above),
            FLIGHTS,
            vec![
                ("minimum_headroom", metres(2.0)),
                ("headroom_obstacles", selector(kind("beam"))),
            ],
            &and(vec![
                measurable(),
                unless_null(&headroom, at_least(mm(headroom.clone()), m(2.0))),
            ]),
        );
        assert_eq!(found, set(&["regular"]));
        let below = || {
            stairs()
                .below("regular", "hall", 1.5)
                .below("irregular", "hall", 2.4)
        };
        let clearance = measured("clearance_below;spaces=space");
        let (found, _) = hold(
            &model,
            &walking(below),
            FLIGHTS,
            vec![
                ("minimum_headroom_below", metres(2.0)),
                ("headroom_below_spaces", selector(kind("space"))),
            ],
            &and(vec![
                measurable(),
                unless_null(&clearance, at_least(mm(clearance.clone()), m(2.0))),
            ]),
        );
        assert_eq!(found, set(&["regular"]));
    }

    #[test]
    fn required_landings_and_landings_per_run_reach_the_verdicts() {
        let flights = || {
            stairs()
                .landing("regular", WalkingEnd::FlightTop, "slab", Some((1.5, 1.5)))
                .landing("regular", WalkingEnd::FlightBottom, "floor", None)
                .landing("irregular", WalkingEnd::FlightTop, "slab", None)
        };
        let present = |end: &str| {
            compare(
                "greaterThanOrEquals",
                measured(&format!("landing_count;landing=slab;end={end}")),
                plain(1.0),
            )
        };
        let (found, _) = hold(
            &model,
            &walking(flights),
            FLIGHTS,
            vec![
                ("landing_objects", slabs()),
                ("landings_required", boolean(true)),
            ],
            &and(vec![present("bottom"), present("top")]),
        );
        assert_eq!(found, set(&["irregular"]));
        let runs = || {
            stairs()
                .landing(
                    "gentle",
                    WalkingEnd::RunBottom(0),
                    "gentle",
                    Some((1.5, 1.5)),
                )
                .landing("gentle", WalkingEnd::RunTop(0), "gentle", Some((1.2, 1.5)))
                .landing(
                    "gentle",
                    WalkingEnd::RunBottom(1),
                    "gentle",
                    Some((1.5, 1.5)),
                )
                .landing("gentle", WalkingEnd::RunTop(1), "slab", Some((2.0, 1.5)))
        };
        let deep = |end: &str, minimum: f64| {
            let depth = field(&format!("{end}_landing_depth"));
            unless_null(&depth, at_least(mm(depth.clone()), m(minimum)))
        };
        let list = "runs;landing=slab,ramp";
        let (found, _) = hold(
            &model,
            &walking(runs),
            RAMPS,
            vec![
                ("width_minimum", metres(1.2)),
                ("landing_objects", slabs()),
                ("landing_depth_minimum", metres(1.5)),
            ],
            &over(
                "all",
                list,
                Some(and(vec![
                    deep("bottom", 1.5),
                    deep("top", 1.5),
                    at_least(mm(field("width")), m(1.2)),
                ])),
            ),
        );
        assert_eq!(found, set(&["gentle"]));
        // A ramp's outermost landings take their own minimum.
        let ends = || {
            stairs()
                .landing(
                    "gentle",
                    WalkingEnd::RunBottom(0),
                    "floor",
                    Some((1.4, 1.5)),
                )
                .landing("gentle", WalkingEnd::RunTop(0), "gentle", Some((1.4, 1.5)))
                .landing(
                    "gentle",
                    WalkingEnd::RunBottom(1),
                    "gentle",
                    Some((1.4, 1.5)),
                )
                .landing("gentle", WalkingEnd::RunTop(1), "slab", Some((1.6, 1.5)))
        };
        let runs_counted = over("count", list, None);
        let minimum = |end: Value| json!({"kind": "if", "branches": [{"when": end, "then": m(1.5)}], "else": m(1.2)});
        let outermost = |end: &str| {
            let depth = field(&format!("{end}_landing_depth"));
            let first = if end == "bottom" {
                compare("equals", field("run"), plain(1.0))
            } else {
                compare("equals", field("run"), runs_counted.clone())
            };
            unless_null(&depth, at_least(mm(depth.clone()), minimum(first)))
        };
        let (found, _) = hold(
            &model,
            &walking(ends),
            RAMPS,
            vec![
                ("landing_objects", slabs()),
                ("landing_depth_minimum", metres(1.2)),
                ("end_landing_depth_minimum", metres(1.5)),
            ],
            &over(
                "all",
                list,
                Some(and(vec![outermost("bottom"), outermost("top")])),
            ),
        );
        assert_eq!(found, set(&["gentle"]));
        // Every run end needs a landing when required.
        let every = || {
            stairs()
                .landing("steep", WalkingEnd::RunBottom(0), "floor", None)
                .landing("gentle", WalkingEnd::RunBottom(0), "floor", None)
                .landing("gentle", WalkingEnd::RunTop(0), "gentle", None)
                .landing("gentle", WalkingEnd::RunBottom(1), "gentle", None)
                .landing("gentle", WalkingEnd::RunTop(1), "slab", None)
        };
        let (found, _) = hold(
            &model,
            &walking(every),
            RAMPS,
            vec![
                ("landing_objects", slabs()),
                ("landings_required", boolean(true)),
            ],
            &over(
                "all",
                list,
                Some(and(vec![field("bottom_landing"), field("top_landing")])),
            ),
        );
        assert_eq!(found, set(&["steep"]));
    }

    #[test]
    fn handrails_on_both_sides_above_a_width_and_extensions_from_the_riser_reach_the_verdicts() {
        let left = |stairs: Stairs| {
            stairs.rail(
                "regular",
                WalkingStretch::Flight,
                "left_rail",
                rail((1.25, 1.3), (-0.3, 1.14), (0.9, 0.9), LEVEL),
            )
        };
        let list = "handrails;rails=railing;reach_across=0.2;reach_above=1.5";
        let rails = |function: &str, value: Value| over(function, list, Some(value));
        for (width, flagged) in [
            (1.0, set(&["irregular", "regular"])),
            (1.5, set(&["irregular"])),
        ] {
            let both = and(vec![
                rails("any", field("left")),
                rails("any", field("right")),
            ]);
            let one = json!({"kind": "or", "operands": [
                rails("any", field("left")), rails("any", field("right"))]});
            let (found, _) = hold(
                &model,
                &walking(move || left(stairs())),
                FLIGHTS,
                handrail_parameters(vec![
                    ("handrail_sides", string("one")),
                    ("handrail_both_sides_above_width", metres(width)),
                ]),
                &json!({"kind": "if", "branches": [{
                    "when": compare("greaterThan", mm(measured("flight_width")), m(width)),
                    "then": both}], "else": one}),
            );
            assert_eq!(found, flagged, "{width}");
        }
        // At most 0.25 m beyond either end.
        let (found, _) = hold(
            &model,
            &walking(move || left(stairs())),
            FLIGHTS,
            handrail_parameters(vec![("handrail_extension_maximum", metres(0.25))]),
            &rails(
                "none",
                json!({"kind": "or", "operands": [
                    and(vec![field("first_on_side"),
                        compare("greaterThan", mm(field("extension_bottom")), m(0.25))]),
                    and(vec![field("last_on_side"),
                        compare("greaterThan", mm(field("extension_top")), m(0.25))])]}),
            ),
        );
        assert_eq!(found, set(&["regular"]));
        // From the riser: the top extension loses the last overhang.
        let from_riser = |minimum: f64| {
            rails(
                "none",
                json!({"kind": "or", "operands": [
                    and(vec![field("first_on_side"),
                        compare("lessThan", mm(field("extension_bottom")), m(minimum))]),
                    and(vec![field("last_on_side"),
                        compare("lessThan", mm(field("extension_top")), m(minimum))])]}),
            )
        };
        let riser_list = format!("{list};from=riser");
        let riser_rails = |minimum: f64| {
            let mut value = from_riser(minimum);
            value["over"]["name"] = json!(riser_list);
            value
        };
        let (found, _) = hold(
            &model,
            &walking(move || left(stairs().flight(overhung()))),
            FLIGHTS,
            handrail_parameters(vec![
                ("handrail_extension_minimum", metres(0.29)),
                ("handrail_extension_from", string("riser")),
            ]),
            &riser_rails(0.29),
        );
        assert_eq!(found, set(&["regular"]));
    }

    #[test]
    fn gentle_winders_reach_the_verdicts() {
        for (minimum, flagged) in [(40.0, set(&["winder"])), (30.0, set(&[]))] {
            let winder_angle = field("winder_angle");
            let (found, _) = hold(
                &model,
                &walking(|| stairs().parts("winder", winder())),
                FLIGHTS,
                vec![("winder_angle_minimum", degrees(minimum))],
                &json!({"kind": "implies",
                    "antecedent": compare("equals", measured("walking_line_turns"), plain(1.0)),
                    "consequent": over(
                    "all",
                    "steps",
                    Some(json!({"kind": "implies",
                        "antecedent": and(vec![
                            defined(&winder_angle),
                            compare("greaterThan", winder_angle.clone(), quantity(1e-9, "rad"))]),
                        "consequent": at_least(winder_angle.clone(), quantity(minimum, "deg"))})),
                )}),
            );
            assert_eq!(found, flagged, "{minimum}");
        }
    }

    #[test]
    fn end_spaces_and_landing_doors_reach_the_verdicts() {
        // A cupboard before the bottom riser of each flight.
        let ends = || {
            stairs()
                .end("regular", WalkingEnd::FlightBottom, minus_x(), 0.0)
                .end("regular", WalkingEnd::FlightTop, x(), 0.84)
                .end("irregular", WalkingEnd::FlightBottom, minus_x(), 0.0)
                .end("irregular", WalkingEnd::FlightTop, x(), 0.84)
        };
        for (depth, floor) in [(1.5, true), (0.9, true), (1.5, false)] {
            let register = move |services: &mut axioval_engine::ServiceRegistry| {
                walking(ends)(services);
                if floor {
                    services
                        .register(FreeSpaceServiceHandle::new(Arc::new(
                            Floor::default().blocker("bin", [-1.2, 0.4], [-1.0, 0.8]),
                        )))
                        .unwrap();
                }
            };
            hold(
                &model,
                &register,
                FLIGHTS,
                vec![
                    ("end_space_depth", metres(depth)),
                    ("end_space_width", metres(1.2)),
                    ("end_space_height", metres(2.0)),
                    ("end_space_obstacles", selector(kind("furniture"))),
                ],
                &none_counted(&format!(
                    "obstructed_end_spaces;obstacles=furniture;depth={depth};width=1.2;height=2"
                )),
            );
        }
        // A ramp's end spaces and the doors at its landings.
        let ramps = || stairs().landing("gentle", WalkingEnd::RunTop(1), "slab", Some((2.0, 1.5)));
        for floor in [true, false] {
            let register = move |services: &mut axioval_engine::ServiceRegistry| {
                walking(ramps)(services);
                if floor {
                    services
                        .register(FreeSpaceServiceHandle::new(Arc::new(
                            Floor::default()
                                .blocker("door", [0.5, 0.2], [1.0, 0.4])
                                .blocker("bin", [3.5, 0.5], [4.0, 1.0]),
                        )))
                        .unwrap();
                }
            };
            hold(
                &model,
                &register,
                RAMPS,
                vec![
                    ("end_space_depth", metres(1.5)),
                    ("end_space_width", metres(1.5)),
                    ("end_space_height", metres(2.0)),
                    ("end_space_obstacles", selector(kind("furniture"))),
                ],
                &none_counted(
                    "obstructed_end_spaces;obstacles=furniture;depth=1.5;width=1.5;height=2;of=ramp",
                ),
            );
            hold(
                &model,
                &register,
                RAMPS,
                vec![
                    ("landing_objects", slabs()),
                    ("landing_doors", selector(kind("door"))),
                    ("landing_door_height", metres(2.0)),
                ],
                &none_counted("landing_door_conflicts;landing=slab;doors=door;height=2;of=ramp"),
            );
        }
    }

    #[test]
    fn doors_swinging_over_landings_reach_the_verdicts() {
        use common::doors::{Doors, hinged};
        // Over a stair's top landing: standing on it, or swinging over it.
        let stair_landing =
            || stairs().landing("regular", WalkingEnd::FlightTop, "slab", Some((2.0, 1.2)));
        for (open, swing, standing) in [
            ([0.0, 1.0, 0.0], false, true),
            ([0.0, -1.0, 0.0], true, false),
            ([0.0, 1.0, 0.0], true, false),
        ] {
            let register = move |services: &mut axioval_engine::ServiceRegistry| {
                walking(stair_landing)(services);
                let floor = if standing {
                    Floor::default().blocker("door", [0.5, 0.2], [1.0, 0.4])
                } else {
                    Floor::default()
                };
                services
                    .register(FreeSpaceServiceHandle::new(Arc::new(floor)))
                    .unwrap();
                services
                    .register(
                        Doors::default()
                            .door(
                                "door",
                                vec![hinged([1.0, 1.7, 0.0], [-1.0, 0.0, 0.0], open, 0.9, false)],
                                1.0,
                                None,
                            )
                            .handle(),
                    )
                    .unwrap();
                services
                    .register(axioval_engine::VerticalExtentServiceHandle::new(Arc::new(
                        DoorHeights,
                    )))
                    .unwrap();
            };
            let mut parameters = vec![
                ("landing_objects", slabs()),
                ("landing_doors", selector(kind("door"))),
                ("landing_door_height", metres(2.0)),
            ];
            if swing {
                parameters.push(("landing_door_swing", boolean(true)));
            }
            let swings = if swing { "yes" } else { "no" };
            hold(
                &model,
                &register,
                FLIGHTS,
                parameters,
                &none_counted(&format!(
                    "landing_door_conflicts;landing=slab;doors=door;height=2;swing={swings}"
                )),
            );
        }
        // Over a ramp's top landing, with or without the door's height.
        for (open, heights) in [
            ([0.0, -1.0, 0.0], true),
            ([0.0, -1.0, 0.0], false),
            ([0.0, 1.0, 0.0], false),
        ] {
            let register = move |services: &mut axioval_engine::ServiceRegistry| {
                walking(|| {
                    stairs().landing("gentle", WalkingEnd::RunTop(1), "slab", Some((2.0, 1.5)))
                })(services);
                services
                    .register(FreeSpaceServiceHandle::new(Arc::new(Floor::default())))
                    .unwrap();
                services
                    .register(
                        Doors::default()
                            .door(
                                "door",
                                vec![hinged([1.0, 2.0, 0.0], [-1.0, 0.0, 0.0], open, 0.9, false)],
                                1.0,
                                None,
                            )
                            .handle(),
                    )
                    .unwrap();
                if heights {
                    services
                        .register(axioval_engine::VerticalExtentServiceHandle::new(Arc::new(
                            DoorHeights,
                        )))
                        .unwrap();
                }
            };
            hold(
                &model,
                &register,
                RAMPS,
                vec![
                    ("landing_objects", slabs()),
                    ("landing_doors", selector(kind("door"))),
                    ("landing_door_height", metres(2.0)),
                    ("landing_door_swing", boolean(true)),
                ],
                &none_counted(
                    "landing_door_conflicts;landing=slab;doors=door;height=2;swing=yes;of=ramp",
                ),
            );
        }
    }

    #[test]
    fn a_whole_stair_its_rise_rails_and_strips_reach_the_verdicts() {
        let stair = (&StairGeometryCheck as &dyn RuleCapability, STAIR, "stair");
        let rails = || {
            Rails::default()
                .apart("r1", "r3", 0.0)
                .apart("r3", "r2", 0.0)
                .apart("l1", "l2", 1.0)
        };
        let whole = |floor: fn() -> Floor| {
            move |services: &mut axioval_engine::ServiceRegistry| {
                walking(two_flight_stairs)(services);
                services
                    .register(FreeSpaceServiceHandle::new(Arc::new(floor())))
                    .unwrap();
                services
                    .register(ProximityServiceHandle::new(Arc::new(rails())))
                    .unwrap();
            }
        };
        let (found, open) = hold(
            &two_flights,
            &whole(Floor::default),
            stair,
            whole_parameters(vec![("maximum_total_rise", metres(1.2))]),
            &at_most(
                mm(measured("stair_rise;stair=parts;flights=flight")),
                m(1.2),
            ),
        );
        assert_eq!(found, set(&["stair"]));
        assert!(open.is_empty());
        let breaks = "handrail_breaks;rails=railing;reach_across=0.2;reach_above=1.5;stair=parts;\
                      flights=flight";
        let (found, _) = hold(
            &two_flights,
            &whole(Floor::default),
            stair,
            handrail_parameters(whole_parameters(vec![(
                "handrail_continuous_across_landings",
                boolean(true),
            )])),
            &none_counted(breaks),
        );
        assert_eq!(found, set(&["stair"]));
        // A door beside the landing breaks the rail there; one elsewhere
        // does not.
        let doors = |floor: fn() -> Floor| {
            (
                whole(floor),
                handrail_parameters(whole_parameters(vec![
                    ("handrail_continuous_across_landings", boolean(true)),
                    ("landing_objects", slabs()),
                    ("handrail_break_doors", selector(kind("door"))),
                    ("landing_door_height", metres(2.0)),
                ])),
            )
        };
        for (floor, flagged) in [
            (
                (|| Floor::default().blocker("exit", [0.5, -0.15], [1.0, -0.05])) as fn() -> Floor,
                set(&[]),
            ),
            (
                (|| Floor::default().blocker("exit", [5.0, 5.0], [6.0, 6.0])) as fn() -> Floor,
                set(&["stair"]),
            ),
        ] {
            let (register, parameters) = doors(floor);
            let (found, _) = hold(
                &two_flights,
                &register,
                stair,
                parameters,
                &none_counted(&format!("{breaks};break_doors=door;landing=slab;height=2")),
            );
            assert_eq!(found, flagged);
        }
    }

    #[test]
    fn tactile_strips_reach_the_verdicts() {
        let ends = || {
            stairs()
                .end("regular", WalkingEnd::FlightBottom, minus_x(), 0.0)
                .end("regular", WalkingEnd::FlightTop, x(), 0.84)
                .end("irregular", WalkingEnd::FlightBottom, minus_x(), 10.0)
                .end("irregular", WalkingEnd::FlightTop, x(), 20.0)
        };
        let strips = || {
            Strips::default()
                .strip("t1", [-0.6, 0.6], [0.3, 0.6], 0.0)
                .strip("t2", [-10.45, 0.6], [0.15, 0.6], 0.0)
                .strip("t3", [20.6, 0.6], [0.3, 0.6], -3.0)
        };
        let tactile = |stairs: fn() -> Stairs, strips: fn() -> Strips| {
            move |services: &mut axioval_engine::ServiceRegistry| {
                walking(stairs)(services);
                services
                    .register(PlanSpanServiceHandle::new(Arc::new(strips())))
                    .unwrap();
                services
                    .register(PlanAreaServiceHandle::new(Arc::new(strips())))
                    .unwrap();
                services
                    .register(VerticalExtentServiceHandle::new(Arc::new(strips())))
                    .unwrap();
            }
        };
        let with_strips = || {
            model()
                .object("t1", "tactile")
                .object("t2", "tactile")
                .object("t3", "tactile")
        };
        let list = "missing_tactile_strips;tactiles=tactile;offset=0.3;depth=0.6";
        let (found, _) = hold(
            &with_strips,
            &tactile(ends, strips),
            FLIGHTS,
            tactile_parameters(vec![]),
            &none_counted(list),
        );
        assert_eq!(found, set(&["irregular", "regular"]));
        // In a whole stair, the landing between flights only when asked.
        for intermediate in [false, true] {
            let yes = if intermediate { "yes" } else { "no" };
            // Each flight counts what the stair's check reports about it.
            let per_flight = format!(
                "{list};intermediate={yes};stair=parts;flights=flight;within=parts:backward"
            );
            let capability = held(
                two_flights(),
                &StairGeometryCheck,
                &rule(
                    STAIR,
                    kind("stair"),
                    tactile_parameters(whole_parameters(vec![(
                        "tactile_on_intermediate_landings",
                        boolean(intermediate),
                    )])),
                ),
                tactile(two_flight_stairs, Strips::default),
            );
            let rewrite = two_flights().evaluate_measured(
                &ExpressionRequirement,
                &rule(
                    "axioval:capability.expression",
                    kind("flight"),
                    vec![(
                        "requirement",
                        ParameterValue::Expression {
                            value: serde_json::from_value(none_counted(&per_flight)).unwrap(),
                        },
                    )],
                ),
                tactile(two_flight_stairs, Strips::default),
            );
            // The capability reports each strip missing on a flight, the
            // rewrite each flight once (divergence D1).
            let parity = axioval_rules::parity::Parity::outcomes()
                .uncounted()
                .compare_evaluations((STAIR, &capability), ("expression", &rewrite));
            assert!(parity.holds(), "{intermediate}:\n{}", parity.diff());
        }
    }

    #[test]
    fn clear_widths_reach_the_verdicts() {
        let clear = "clear_width;obstacles=railing;band_from=0.5;band_to=1.5";
        let narrowed = || {
            Narrowed {
                stairs: stairs(),
                ..Narrowed::default()
            }
            .width(
                "regular",
                WalkingStretch::Flight,
                1.0,
                &["left_rail", "low_rail"],
            )
            .width("gentle", WalkingStretch::Run(1), 1.3, &["ramp_rail"])
        };
        let narrow = |services: &mut axioval_engine::ServiceRegistry| {
            services
                .register(WalkingSurfaceServiceHandle::new(Arc::new(narrowed())))
                .unwrap();
        };
        let with_wall = || model().object("wall", "wall");
        hold(
            &with_wall,
            &narrow,
            FLIGHTS,
            clear_parameters(1.1),
            &and(vec![measurable(), at_least(mm(measured(clear)), m(1.1))]),
        );
        hold(
            &with_wall,
            &narrow,
            RAMPS,
            clear_parameters(1.4),
            &at_least(mm(measured(&format!("{clear};along=runs"))), m(1.4)),
        );
        // A landing's own and the least of the flight's and its landings'.
        let landing = |high: &'static [&'static str]| {
            move |services: &mut axioval_engine::ServiceRegistry| {
                services
                    .register(WalkingSurfaceServiceHandle::new(Arc::new(
                        Narrowed {
                            stairs: stairs(),
                            ..Narrowed::default()
                        }
                        .landing(
                            "regular",
                            WalkingEnd::FlightTop,
                            ("slab", 1.0),
                            (&["left_rail"], high),
                        ),
                    )))
                    .unwrap();
            }
        };
        let landing_width = |end: &str| {
            measured(&format!(
                "landing_clear_width;landing=slab;end={end};obstacles=railing;band_from=0.5;\
                 band_to=1.5"
            ))
        };
        let wide = |value: Value, minimum: f64| {
            unless_null(&value, at_least(mm(value.clone()), m(minimum)))
        };
        for (high, minimum) in [(&["low_rail"][..], 1.1), (&[][..], 0.9)] {
            hold(
                &with_wall,
                &landing(high),
                FLIGHTS,
                landing_clear_parameters(minimum, minimum),
                &and(vec![
                    measurable(),
                    wide(landing_width("bottom"), minimum),
                    wide(landing_width("top"), minimum),
                    at_least(
                        mm(json!({"kind": "coalesce", "operands": [
                            {"kind": "min", "operands": [measured(clear), landing_width("top")]},
                            measured(clear)]})),
                        m(minimum),
                    ),
                ]),
            );
        }
    }

    #[test]
    fn ramp_rails_continuing_and_over_surfaces_reach_the_verdicts() {
        let near = |proximity: fn() -> Box<dyn ProximityService>, stairs: fn() -> Stairs| {
            move |services: &mut axioval_engine::ServiceRegistry| {
                walking(stairs)(services);
                services
                    .register(ProximityServiceHandle::new(Arc::from(proximity())))
                    .unwrap();
            }
        };
        let breaks = "handrail_breaks;rails=railing;reach_across=0.2;reach_above=1.5;of=ramp;\
                      tolerance=0.1";
        let proximities: [fn() -> Box<dyn ProximityService>; 4] = [
            || Box::new(Rails::default().apart("lower_piece", "upper_piece", 0.4)),
            || Box::new(Rails::default().apart("lower_piece", "upper_piece", 0.05)),
            || {
                Box::new(
                    Rails::default()
                        .apart("lower_piece", "ramp_rail", 0.0)
                        .apart("ramp_rail", "upper_piece", 0.0),
                )
            },
            || {
                let mut straddling = Measured::default();
                straddling
                    .0
                    .insert(("lower_piece".into(), "upper_piece".into()), (0.05, 0.2));
                Box::new(straddling)
            },
        ];
        for proximity in proximities {
            hold(
                &model,
                &near(proximity, ramp_in_pieces),
                RAMPS,
                continuity_parameters(0.1),
                &none_counted(breaks),
            );
        }
        let over = "rails_over_surfaces;rails=railing;reach_across=0.2;reach_above=1.5;\
                    surfaces=space";
        let footprints: [fn() -> Box<dyn ProximityService>; 4] = [
            || Box::new(Footprints::default().plan("ramp_rail", "hall", (0.0, 0.0))),
            || Box::new(Footprints::default()),
            || {
                Box::new(
                    Footprints::default()
                        .touching("ramp_rail", "lower_piece")
                        .plan("lower_piece", "hall", (0.0, 0.0)),
                )
            },
            || Box::new(Footprints::default().plan("ramp_rail", "hall", (0.0, f64::INFINITY))),
        ];
        for footprint in footprints {
            hold(
                &model,
                &near(footprint, railed_ramp),
                RAMPS,
                obstruction_parameters(),
                &none_counted(over),
            );
        }
    }

    /// The landing at `end` at least the width it is compared with.
    fn landing_at_least_walking_width(end: &str) -> Value {
        let size = |what: &str| measured(&format!("landing_{what};landing=slab;end={end}"));
        let reference = mm(measured(&format!("end_width;end={end}")));
        json!({"kind": "implies",
            "antecedent": compare("greaterThanOrEquals",
                measured(&format!("landing_count;landing=slab;end={end}")), plain(1.0)),
            "consequent": and(vec![
                at_least(mm(size("depth")), reference.clone()),
                at_least(mm(size("width")), reference)])})
    }

    #[test]
    fn landings_compared_with_the_walking_width_reach_the_verdicts() {
        let unmeasured = || {
            stairs()
                .flight({
                    let treads = vec![
                        Tread::try_new(point(0.17), point(0.0), point(0.28)).unwrap(),
                        Tread::try_new(point(0.34), point(0.28), point(0.56)).unwrap(),
                    ];
                    TreadFlight::try_new(
                        straight("irregular"),
                        WalkingLine::Straight(x()),
                        point(0.0),
                        point(0.34),
                        treads,
                        Evidence::exact(source(), "tread-flight:irregular"),
                    )
                    .unwrap()
                })
                .landing("regular", WalkingEnd::FlightTop, "slab", None)
                .landing("irregular", WalkingEnd::FlightTop, "slab", Some((2.0, 2.0)))
        };
        hold(
            &model,
            &walking(unmeasured),
            FLIGHTS,
            vec![
                ("landing_objects", slabs()),
                ("landing_at_least_walking_width", boolean(true)),
            ],
            &and(vec![
                landing_at_least_walking_width("bottom"),
                landing_at_least_walking_width("top"),
            ]),
        );
    }

    #[test]
    fn turning_flights_reach_the_verdicts() {
        let rail_list = "handrails;rails=railing;reach_across=0.2;reach_above=1.5";
        let present = |end: &str| {
            compare(
                "greaterThanOrEquals",
                measured(&format!("landing_count;landing=slab;end={end}")),
                plain(1.0),
            )
        };
        let clearance = measured("clearance_below;spaces=space");
        let open_parts = || {
            Stairs::default()
                .parts("winder", winder())
                .below("winder", "hall", 1.8)
                .landing("winder", WalkingEnd::FlightTop, "slab", Some((2.0, 2.0)))
                .rail(
                    "winder",
                    WalkingStretch::Flight,
                    "left_rail",
                    rail((0.95, 1.0), (-0.3, 1.14), (0.9, 0.9), LEVEL),
                )
        };
        hold(
            &model,
            &walking(open_parts),
            FLIGHTS,
            handrail_parameters(vec![
                ("width_minimum", metres(0.8)),
                ("landing_objects", slabs()),
                ("landings_required", boolean(true)),
                ("minimum_headroom_below", metres(2.0)),
                ("headroom_below_spaces", selector(kind("space"))),
                ("handrail_height_minimum", metres(0.8)),
            ]),
            &and(vec![
                measurable(),
                unless_null(&clearance, at_least(mm(clearance.clone()), m(2.0))),
                at_least(mm(measured("flight_width")), m(0.8)),
                present("bottom"),
                present("top"),
                over(
                    "none",
                    rail_list,
                    Some(compare("lessThan", mm(field("height_lowest")), m(0.8))),
                ),
            ]),
        );
        // In parts: the landing against its tread, the rails per part.
        let y = MetricDirection::try_new([0.0, 1.0, 0.0]).unwrap();
        let in_parts = move || {
            let parts = vec![
                StretchPart::try_new(x(), (point(0.0), point(0.9))).unwrap(),
                StretchPart::try_new(y, (point(-1.2), point(-0.3))).unwrap(),
            ];
            Stairs::default()
                .parts("winder", winder())
                .in_parts("winder", parts)
                .landing("winder", WalkingEnd::FlightTop, "slab", Some((2.0, 0.8)))
                .rail(
                    "winder",
                    WalkingStretch::Flight,
                    "left_rail",
                    rail((0.95, 1.0), (-0.3, 0.6), (0.9, 0.9), (Some(0.0), None)),
                )
                .rail(
                    "winder",
                    WalkingStretch::Flight,
                    "upper_piece",
                    rail((-0.25, -0.2), (0.5, 1.42), (0.9, 0.9), (None, Some(0.0))).in_part(1),
                )
                .rail(
                    "winder",
                    WalkingStretch::Flight,
                    "low_rail",
                    rail((-1.3, -1.25), (0.5, 1.42), (0.9, 0.9), (None, Some(0.0))).in_part(1),
                )
        };
        let short = |piece: &str, extension: &str| {
            let reach = field(extension);
            and(vec![
                field(piece),
                json!({"kind": "or", "operands": [
                    {"kind": "not", "operand": defined(&reach)},
                    compare("lessThan", mm(reach.clone()), m(0.3))]}),
            ])
        };
        let level = |rise: &str| {
            compare(
                "greaterThan",
                json!({"kind": "abs", "operand": field(rise)}),
                m(1e-6),
            )
        };
        let list = format!("{rail_list};level_over=0.3");
        let rails = |function: &str, value: Value| over(function, &list, Some(value));
        hold(
            &model,
            &walking(in_parts),
            FLIGHTS,
            handrail_parameters(vec![
                ("landing_objects", slabs()),
                ("landing_at_least_walking_width", boolean(true)),
                ("handrail_height_minimum", metres(0.8)),
                ("handrail_extension_minimum", metres(0.3)),
                ("handrail_gap_maximum", metres(0.05)),
                ("handrail_sides", string("both")),
            ]),
            // The rails first: a rewrite cites what decided it, and the
            // capability's findings read as inexact when any one is.
            &and(vec![
                rails(
                    "none",
                    json!({"kind": "or", "operands": [
                        compare("lessThan", mm(field("height_lowest")), m(0.8)),
                        short("first_on_side", "extension_bottom"),
                        short("last_on_side", "extension_top"),
                        and(vec![field("first_on_side"),
                            defined(&field("extension_bottom")), level("bottom_rise")]),
                        and(vec![field("last_on_side"),
                            defined(&field("extension_top")), level("top_rise")]),
                        and(vec![defined(&field("gap_after")),
                            compare("greaterThan", mm(field("gap_after")), m(0.05))])]}),
                ),
                rails("any", field("left")),
                rails("any", field("right")),
                landing_at_least_walking_width("bottom"),
                landing_at_least_walking_width("top"),
            ]),
        );
    }

    #[test]
    fn a_service_without_landings_leaves_the_rewrite_open_too() {
        struct FlightsOnly;
        impl WalkingSurfaceService for FlightsOnly {
            fn measure_tread_flight(
                &self,
                request: &TreadFlightRequest,
            ) -> Result<TreadFlight, WalkingSurfaceError> {
                stairs().measure_tread_flight(request)
            }
            fn measure_sloped_runs(
                &self,
                object: &ObjectId,
            ) -> Result<SlopedSurface, WalkingSurfaceError> {
                stairs().measure_sloped_runs(object)
            }
            fn measure_headroom(
                &self,
                request: &HeadroomRequest,
            ) -> Result<Headroom, WalkingSurfaceError> {
                stairs().measure_headroom(request)
            }
        }
        let present = |end: &str| {
            compare(
                "greaterThanOrEquals",
                measured(&format!("landing_count;landing=slab;end={end}")),
                plain(1.0),
            )
        };
        let clearance = measured("clearance_below;spaces=space");
        hold(
            &model,
            &|services: &mut axioval_engine::ServiceRegistry| {
                services
                    .register(WalkingSurfaceServiceHandle::new(Arc::new(FlightsOnly)))
                    .unwrap();
            },
            FLIGHTS,
            vec![
                ("landing_objects", slabs()),
                ("landings_required", boolean(true)),
                ("minimum_headroom_below", metres(2.0)),
                ("headroom_below_spaces", selector(kind("space"))),
            ],
            &and(vec![
                measurable(),
                present("bottom"),
                present("top"),
                unless_null(&clearance, at_least(mm(clearance.clone()), m(2.0))),
            ]),
        );
    }
}

/// Coordinates as a file writes them, to nine decimals (#560): a length
/// between two of them is off by up to a nanometre, and what is computed
/// from several lengths by more.
mod nine_decimals {
    use super::*;

    fn written(value: f64) -> f64 {
        format!("{value:.9}").parse().unwrap()
    }

    /// Positions along a line and the run's length and slope, none of them
    /// short in decimals.
    fn placed() -> impl Iterator<Item = (f64, f64, f64)> {
        [0.15_f64, 0.4, 1.0, 3.0, 9.0]
            .into_iter()
            .flat_map(|length| {
                (0..40_u32).map(move |index| {
                    let index = f64::from(index);
                    (length + index / 700.0, 0.7 + index / 7.0, index / 13.0)
                })
            })
    }

    /// Runs of `slope` and the lengths, foot and starts given, as written.
    fn runs(slopes: &[f64], (length, start, bottom): (f64, f64, f64)) -> SlopedSurface {
        let (mut start, mut bottom) = (start, bottom);
        let runs = slopes
            .iter()
            .map(|slope| {
                let run = SlopedRun::try_new(
                    x(),
                    point(written(bottom)),
                    point(written(bottom + slope * length)),
                    point(written(start)),
                    point(written(start + length)),
                )
                .unwrap();
                start += length + 1.0 / 3.0;
                bottom += slope * length;
                run
            })
            .collect();
        SlopedSurface::try_new(id("r"), runs, Evidence::exact(source(), "runs")).unwrap()
    }

    fn judge(surface: SlopedSurface, parameters: Vec<(&str, ParameterValue)>) -> [usize; 2] {
        let evaluation = held(
            Model::default().object("r", "ramp"),
            &RampGeometryCheck,
            &rule(RAMP, kind("ramp"), parameters),
            |services| {
                services
                    .register(WalkingSurfaceServiceHandle::new(Arc::new(
                        Stairs::default().ramp(surface),
                    )))
                    .unwrap();
            },
        );
        [findings(&evaluation).len(), unevaluated(&evaluation).len()]
    }

    fn at_most(slope: f64) -> Vec<(&'static str, ParameterValue)> {
        vec![(
            "slope_limits",
            ParameterValue::Table {
                value: vec![limit(slope, None, None)],
            },
        )]
    }

    #[test]
    fn a_ramp_at_its_slope_limit_is_not_found() {
        for slope in [0.01, 0.06, 1.0 / 12.0] {
            for at in placed() {
                assert_eq!(
                    judge(runs(&[slope], at), at_most(slope)),
                    [0, 0],
                    "{slope} {at:?}"
                );
            }
        }
    }

    /// Beyond what two lengths of 2 nm leave of a slope, it is too steep.
    #[test]
    fn a_ramp_steeper_than_its_coordinates_explain_is_found() {
        let slope = 0.06;
        for at in placed() {
            let steep = slope + 3.5e-9 * (1.0 + slope) / at.0;
            assert_eq!(judge(runs(&[steep], at), at_most(slope)), [1, 0], "{at:?}");
        }
    }

    #[test]
    fn runs_of_one_slope_do_not_differ() {
        for slope in [0.01, 0.06] {
            for at in placed() {
                let equal = runs(&[slope; 3], at);
                assert_eq!(
                    judge(equal, vec![("slope_tolerance", number(0.0))]),
                    [0, 0],
                    "{slope} {at:?}"
                );
                let steeper = slope + 5.5e-9 * (1.0 + slope) / at.0;
                assert_eq!(
                    judge(
                        runs(&[slope, steeper], at),
                        vec![("slope_tolerance", number(0.0))]
                    ),
                    [1, 0],
                    "{slope} {at:?}"
                );
            }
        }
    }

    /// A run of a hundredth of a millimetre has no slope anyone could tell
    /// from the limit; one far steeper is still found.
    #[test]
    fn a_run_too_short_to_tell_its_slope_is_not_evaluated() {
        let short = (1e-5, 0.0, 0.0);
        assert_eq!(judge(runs(&[0.06], short), at_most(0.06)), [0, 1]);
        assert_eq!(judge(runs(&[0.0602], short), at_most(0.06)), [0, 1]);
        assert_eq!(judge(runs(&[0.5], short), at_most(0.06)), [1, 0]);
        assert_eq!(judge(runs(&[0.01], short), at_most(0.06)), [0, 0]);
        assert_eq!(
            judge(
                runs(&[0.06; 2], short),
                vec![("slope_tolerance", number(0.0))]
            ),
            [0, 1]
        );
    }

    /// The winder of [`winder`] with nosings of `length`, turning by `angles`.
    fn wound(angles: [f64; 2], length: f64, at: f64) -> Parts {
        let mut parts = winding(angles);
        let nosings = [
            0.0,
            0.0,
            angles[0],
            angles[0] + angles[1],
            angles[0] + angles[1],
        ];
        let shorten = |treads: Vec<Tread>| -> Vec<Tread> {
            treads
                .into_iter()
                .zip(nosings)
                .map(|(tread, angle)| {
                    let (sin, cos) = (angle + at).sin_cos();
                    let end = |along: f64| [written(at + along * cos), written(at + along * sin)];
                    tread.with_nosing(PlanSegment::try_new(end(0.0), end(length), 0.0).unwrap())
                })
                .collect()
        };
        parts.inner = parts.inner.map(shorten);
        parts.treads = shorten(parts.treads);
        parts
    }

    fn winders(parts: Parts, name: &str, limit: f64) -> [usize; 2] {
        let evaluation = check_stairs(
            Model::default().object("winder", "flight"),
            Stairs::default().parts("winder", parts),
            vec![(
                name,
                ParameterValue::Quantity {
                    value: limit,
                    unit: "rad".into(),
                },
            )],
        );
        [findings(&evaluation).len(), unevaluated(&evaluation).len()]
    }

    /// Nosings not turned at all, and turned exactly by the limit, whatever
    /// way the stair stands.
    #[test]
    fn winders_at_their_limit_and_straight_treads_are_not_found() {
        for limit in [0.05, 0.2, 0.5] {
            for length in [0.2, 0.9] {
                for index in 0..25_u32 {
                    let at = 0.1 + f64::from(index) / 17.0;
                    for name in ["winder_angle_minimum", "winder_angle_maximum"] {
                        let parts = wound([limit; 2], length, at);
                        assert_eq!(winders(parts, name, limit), [0, 0], "{name} {limit} {at}");
                    }
                    let off = limit + 9e-9 / length;
                    let sharp = wound([off; 2], length, at);
                    assert_eq!(winders(sharp, "winder_angle_maximum", limit), [1, 0]);
                    let gentle = wound([limit - 9e-9 / length; 2], length, at);
                    assert_eq!(winders(gentle, "winder_angle_minimum", limit), [1, 0]);
                }
            }
        }
        // Too short a nosing tells no direction near the limit.
        let short = wound([0.5; 2], 0.002, 0.1);
        assert_eq!(winders(short, "winder_angle_maximum", 0.5), [0, 1]);
    }

    /// A step length is two risers and a going, each off by a length's
    /// rounding; the spread of the risers two of them.
    #[test]
    fn steps_at_their_limits_are_not_found() {
        let going = 0.28 + 1.0 / 7000.0;
        let flight = |risers: &[f64], [first, start]: [f64; 2]| {
            let mut elevation = first;
            let treads: Vec<Tread> = risers
                .iter()
                .enumerate()
                .map(|(step, riser)| {
                    elevation += riser;
                    #[allow(clippy::cast_precision_loss)]
                    let front = start + going * step as f64;
                    Tread::try_new(
                        point(written(elevation)),
                        point(written(front)),
                        point(written(front + going)),
                    )
                    .unwrap()
                })
                .collect();
            let top = treads.last().unwrap().elevation();
            Parts {
                line: WalkingLine::Straight(x()),
                base: point(written(first)),
                top,
                inner: None,
                treads,
                evidence: Evidence::exact(source(), "flight"),
                arrival: Arrival::Shown,
            }
        };
        let judge = |parts: Parts, parameters: Vec<(&str, ParameterValue)>| {
            let evaluation = check_stairs(
                Model::default().object("f", "flight"),
                Stairs::default().parts("f", parts),
                parameters,
            );
            [findings(&evaluation).len(), unevaluated(&evaluation).len()]
        };
        let riser = 0.17 + 1.0 / 7000.0;
        let step = 2.0 * riser + going;
        for index in 0..60_u32 {
            let at = [f64::from(index) / 7.0, f64::from(index) / 11.0];
            for (name, value) in [
                ("step_length_minimum", step),
                ("step_length_maximum", step),
                ("riser_tolerance", 0.0),
                ("going_tolerance", 0.0),
            ] {
                assert_eq!(
                    judge(flight(&[riser; 6], at), vec![(name, metres(value))]),
                    [0, 0],
                    "{name} {at:?}"
                );
            }
        }
        for (name, value) in [
            ("step_length_maximum", 2.0 * 0.17 + going - 8e-9),
            ("step_length_minimum", 2.0 * 0.17 + going + 8e-9),
        ] {
            let exact = flight(&[0.17; 3], [0.0; 2]);
            assert_eq!(judge(exact, vec![(name, metres(value))]), [1, 0], "{name}");
        }
        let uneven = flight(&[0.17, 0.170_000_005], [0.0; 2]);
        assert_eq!(
            judge(uneven, vec![("riser_tolerance", metres(0.0))]),
            [1, 0]
        );
    }
}

/// How far a generated value lies off its limit: on it, or off by a little
/// less or more than `rounding` either way, or by the rounding of a length
/// where that is another (#557).
fn off(rounding: f64) -> impl proptest::strategy::Strategy<Value = f64> {
    use proptest::prelude::*;
    (
        prop_oneof![
            2 => Just(0.0),
            2 => Just(0.8 * rounding),
            2 => Just(1.2 * rounding),
            1 => Just(0.2 * rounding),
            1 => Just(4.0 * rounding),
        ],
        any::<bool>(),
    )
        .prop_map(|(off, over)| if over { off } else { -off })
}

/// Generated ramps held to the implementation `ramp-geometry` replaced:
/// runs of random rise, length and width, landings of random size (or none,
/// or no rectangle) at their ends, under random slope limits, tolerance,
/// widths and landing minimums, every outcome under `Parity::contract()`.
mod generated_ramps {
    use super::*;
    use proptest::collection::vec;
    use proptest::prelude::*;

    /// One run: its rise and length in mm, and its width (none where its
    /// sides are not measured).
    type Run = (u32, u32, Option<u32>);

    /// A [`Run`] in metres.
    type Metres = (f64, f64, Option<f64>);

    /// An [`End`] in metres.
    type EndMetres = Option<Option<(f64, f64)>>;

    /// The landing at a run's end: none, one filling no rectangle, or its
    /// depth and width in mm.
    type End = Option<Option<(u32, u32)>>;

    fn run() -> impl Strategy<Value = Run> {
        (
            50u32..900,
            1000u32..12_000,
            proptest::option::weighted(0.9, 800u32..2400),
        )
    }

    fn end() -> impl Strategy<Value = End> {
        prop_oneof![
            Just(None),
            Just(Some(None)),
            (600u32..2600, 600u32..2600).prop_map(|size| Some(Some(size))),
        ]
    }

    /// A slope limit row: its slope in ‰ and its longest run and highest
    /// rise in mm.
    type Limit = (u32, Option<u32>, Option<u32>);

    fn limit_row() -> impl Strategy<Value = Limit> {
        (
            20u32..200,
            proptest::option::of(2000u32..12_000),
            proptest::option::of(200u32..1000),
        )
    }

    fn mm(value: u32) -> f64 {
        f64::from(value) / 1000.0
    }

    fn surface(runs: &[Metres]) -> SlopedSurface {
        let (mut start, mut bottom) = (0.0, 0.0);
        let runs = runs
            .iter()
            .map(|&(rise, length, width)| {
                let run = SlopedRun::try_new(
                    x(),
                    point(bottom),
                    point(bottom + rise),
                    point(start),
                    point(start + length),
                )
                .unwrap();
                let run = match width {
                    Some(width) => run.with_sides(point(0.0), point(width)).unwrap(),
                    None => run,
                };
                start += length + 1.5;
                bottom += rise;
                run
            })
            .collect();
        let evidence = Evidence::exact(source(), "sloped-runs:r".to_owned());
        SlopedSurface::try_new(id("r"), runs, evidence).unwrap()
    }

    fn hold(runs: &[Metres], ends: &[EndMetres], parameters: Vec<(&str, ParameterValue)>) {
        let mut stairs = Stairs::default().ramp(surface(runs));
        for (index, _) in runs.iter().enumerate() {
            for (offset, which) in [
                (0, WalkingEnd::RunBottom(index)),
                (1, WalkingEnd::RunTop(index)),
            ] {
                if let Some(Some(landing)) = ends.get(2 * index + offset) {
                    stairs = stairs.landing("r", which, "slab", *landing);
                }
            }
        }
        let stairs = Arc::new(stairs);
        // Holding the template to its reference is the assertion.
        held(
            Model::default().object("r", "ramp").object("slab", "slab"),
            &RampGeometryCheck,
            &rule(RAMP, kind("ramp"), parameters),
            move |services| {
                services
                    .register(WalkingSurfaceServiceHandle::new(stairs.clone()))
                    .unwrap();
            },
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 96,
            failure_persistence: None,
            ..ProptestConfig::default()
        })]

        #[test]
        fn generated_ramps_hold_parity(
            runs in vec(run(), 1..4),
            ends in vec(end(), 8),
            limits in vec(limit_row(), 0..3),
            tolerance in proptest::option::of(0u32..60),
            widths in (proptest::option::of(800u32..1600), proptest::option::of(1200u32..2400)),
            sizes in (
                proptest::option::of(800u32..2000),
                proptest::option::of(800u32..2000),
                proptest::option::of(800u32..2400),
                proptest::option::of(800u32..2400),
            ),
            flags in (any::<bool>(), any::<bool>()),
        ) {
            let mut parameters = vec![(
                "slope_limits",
                ParameterValue::Table {
                    value: limits
                        .iter()
                        .map(|(slope, length, rise)| {
                            limit(
                                f64::from(*slope) / 1000.0,
                                length.map(mm),
                                rise.map(mm),
                            )
                        })
                        .collect(),
                },
            )];
            if let Some(tolerance) = tolerance {
                parameters.push(("slope_tolerance", number(f64::from(tolerance) / 1000.0)));
            }
            let (low, high) = widths;
            if let (Some(low), Some(high)) = (low, high) {
                if low <= high {
                    parameters.push(("width_minimum", metres(mm(low))));
                    parameters.push(("width_maximum", metres(mm(high))));
                }
            } else if let Some(low) = low {
                parameters.push(("width_minimum", metres(mm(low))));
            }
            let (depth, width, end_depth, end_width) = sizes;
            let (walking, required) = flags;
            let mut landings = Vec::new();
            for (name, value) in [
                ("landing_depth_minimum", depth),
                ("landing_width_minimum", width),
                ("end_landing_depth_minimum", end_depth),
                ("end_landing_width_minimum", end_width),
            ] {
                if let Some(value) = value {
                    landings.push((name, metres(mm(value))));
                }
            }
            if walking {
                landings.push(("landing_at_least_walking_width", boolean(true)));
            }
            if required {
                landings.push(("landings_required", boolean(true)));
            }
            if !landings.is_empty() {
                parameters.push(("landing_objects", slabs()));
                parameters.extend(landings);
            }
            let runs: Vec<Metres> = runs
                .iter()
                .map(|(rise, length, width)| (mm(*rise), mm(*length), width.map(mm)))
                .collect();
            let ends: Vec<_> = ends
                .iter()
                .map(|end| end.map(|size| size.map(|(depth, width)| (mm(depth), mm(width)))))
                .collect();
            hold(&runs, &ends, parameters);
        }

        /// Runs and landings on their limits, or off them by about the
        /// rounding a length or a slope is judged within (#557).
        #[test]
        fn generated_ramps_at_their_limits_hold_parity(
            (slope, length) in (1u32..200, 1000u32..12_000),
            runs in vec((off(2e-9), off(2e-9), off(1e-8), off(2e-9), any::<bool>()), 1..4),
            ends in vec((off(2e-9), off(2e-9)), 8),
            apart in (0u32..60, off(1e-8), any::<bool>()),
        ) {
            let (slope, length) = (f64::from(slope) / 1000.0, mm(length));
            let (apart, apart_off, limit_rise) = apart;
            let apart = f64::from(apart) / 1000.0;
            let rise = slope * length;
            let runs: Vec<Metres> = runs
                .into_iter()
                .enumerate()
                .map(|(index, (rise_off, length_off, slope_off, width_off, by_slope))| {
                    // Every second run steeper by the tolerance.
                    let steeper = if index % 2 == 1 { apart * (1.0 + apart_off) } else { 0.0 };
                    let length = length + length_off;
                    let rise = if by_slope {
                        (slope * (1.0 + slope_off) + steeper) * length
                    } else {
                        rise + steeper * length + rise_off
                    };
                    (rise, length, Some(1.2 + width_off))
                })
                .collect();
            let ends: Vec<_> = ends
                .into_iter()
                .map(|(depth, width)| Some(Some((1.5 + depth, 1.2 + width))))
                .collect();
            hold(&runs, &ends, vec![
                ("slope_limits", ParameterValue::Table {
                    value: vec![limit(slope, Some(length), limit_rise.then_some(rise))],
                }),
                ("slope_tolerance", number(apart)),
                ("width_minimum", metres(1.2)),
                ("landing_objects", slabs()),
                ("landing_depth_minimum", metres(1.5)),
                ("landing_width_minimum", metres(1.2)),
                ("landing_at_least_walking_width", boolean(true)),
            ]);
        }
    }
}

/// Generated flights held to the implementation `stair-geometry` replaced:
/// risers of random height, measured exactly or within a margin, of random
/// width, with landings of random size (or none, or no rectangle) at their
/// ends, under random step, count, rise, tolerance, width and landing
/// bounds, every outcome under `Parity::contract()`.
mod generated_flights {
    use super::*;
    use proptest::collection::vec;
    use proptest::prelude::*;

    /// The landing at an end: none, one filling no rectangle, or its depth
    /// and width in mm.
    type End = Option<Option<(u32, u32)>>;

    fn end() -> impl Strategy<Value = End> {
        prop_oneof![
            Just(None),
            Just(Some(None)),
            (600u32..2400, 600u32..2400).prop_map(|size| Some(Some(size))),
        ]
    }

    fn mm(value: u32) -> f64 {
        f64::from(value) / 1000.0
    }

    /// A range in mm, either end possibly unstated, the minimum below.
    fn bounds(
        low: std::ops::Range<u32>,
        spread: u32,
    ) -> impl Strategy<Value = (Option<u32>, Option<u32>)> {
        (proptest::option::of(low), proptest::option::of(0..spread)).prop_map(
            |(low, spread)| match (low, spread) {
                (Some(low), Some(spread)) => (Some(low), Some(low + spread)),
                (low, None) => (low, None),
                (None, Some(spread)) => (None, Some(200 + spread)),
            },
        )
    }

    fn push_range(
        parameters: &mut Vec<(&'static str, ParameterValue)>,
        (minimum, maximum): (&'static str, &'static str),
        (low, high): (Option<u32>, Option<u32>),
    ) {
        if let Some(low) = low {
            parameters.push((minimum, metres(mm(low))));
        }
        if let Some(high) = high {
            parameters.push((maximum, metres(mm(high))));
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 96,
            failure_persistence: None,
            ..ProptestConfig::default()
        })]

        #[test]
        fn generated_flights_hold_parity(
            risers in vec(140u32..220, 2..12),
            margin in prop_oneof![Just(0u32), 1u32..5],
            width in 800u32..1600,
            ends in vec(end(), 2),
            riser in bounds(140..190, 60),
            going in bounds(240..300, 80),
            step in bounds(560..640, 100),
            count in (proptest::option::of(2i64..8), proptest::option::of(0i64..10)),
            rise in proptest::option::of(800u32..2400),
            tolerances in (proptest::option::of(0u32..30), proptest::option::of(0u32..10)),
            widths in bounds(800..1400, 600),
            sizes in (proptest::option::of(800u32..2000), proptest::option::of(800u32..2000)),
            flags in (any::<bool>(), any::<bool>()),
        ) {
            let risers: Vec<f64> = risers.iter().copied().map(mm).collect();
            let mut stairs = Stairs::default().flight(wide_flight(
                "f",
                &risers,
                mm(margin),
                mm(width),
            ));
            for (which, landing) in [WalkingEnd::FlightBottom, WalkingEnd::FlightTop]
                .into_iter()
                .zip(&ends)
            {
                if let Some(landing) = landing {
                    stairs = stairs.landing(
                        "f",
                        which,
                        "slab",
                        landing.map(|(depth, width)| (mm(depth), mm(width))),
                    );
                }
            }
            let mut parameters = vec![("forbid_open_risers", boolean(true))];
            push_range(&mut parameters, ("riser_minimum", "riser_maximum"), riser);
            push_range(&mut parameters, ("going_minimum", "going_maximum"), going);
            push_range(&mut parameters, ("step_length_minimum", "step_length_maximum"), step);
            push_range(&mut parameters, ("width_minimum", "width_maximum"), widths);
            let (least, more) = count;
            if let Some(least) = least {
                parameters.push(("minimum_risers", ParameterValue::Integer { value: least }));
            }
            if let Some(more) = more {
                let most = least.unwrap_or(0) + more;
                parameters.push(("maximum_risers", ParameterValue::Integer { value: most }));
            }
            if let Some(rise) = rise {
                parameters.push(("maximum_rise", metres(mm(rise))));
            }
            let (risers_apart, goings_apart) = tolerances;
            if let Some(tolerance) = risers_apart {
                parameters.push(("riser_tolerance", metres(mm(tolerance))));
            }
            if let Some(tolerance) = goings_apart {
                parameters.push(("going_tolerance", metres(mm(tolerance))));
            }
            let (depth, landing_width) = sizes;
            let (walking, required) = flags;
            let mut landings = Vec::new();
            if let Some(depth) = depth {
                landings.push(("landing_depth_minimum", metres(mm(depth))));
            }
            if let Some(landing_width) = landing_width {
                landings.push(("landing_width_minimum", metres(mm(landing_width))));
            }
            if walking {
                landings.push(("landing_at_least_walking_width", boolean(true)));
            }
            if required {
                landings.push(("landings_required", boolean(true)));
            }
            if !landings.is_empty() {
                parameters.push(("landing_objects", slabs()));
                parameters.extend(landings);
            }
            let stairs = Arc::new(stairs);
            // Holding the template to its reference is the assertion.
            held(
                Model::default().object("f", "flight").object("slab", "slab"),
                &StairGeometryCheck,
                &rule(STAIR, kind("flight"), parameters),
                move |services| {
                    services
                        .register(WalkingSurfaceServiceHandle::new(stairs.clone()))
                        .unwrap();
                },
            );
        }

        /// Steps, widths, landings and winder angles on their limits, or off
        /// them by about the rounding each is judged within (#557).
        #[test]
        fn generated_flights_at_their_limits_hold_parity(
            risers in vec((off(2e-9), any::<bool>()), 2..8),
            (riser, spread) in (140u32..200, 0u32..20),
            (width, rise) in (off(2e-9), off(2e-9)),
            (apart, going, step) in (off(2e-9), off(2e-9), off(2e-9)),
            ends in vec((off(2e-9), off(2e-9)), 2),
            angles in vec((off(1e-8), off(4e-9)), 2),
            degree in 1u32..60,
        ) {
            let (low, high) = (mm(riser), mm(riser + spread));
            let heights: Vec<f64> = risers
                .iter()
                .map(|(off, upper)| if *upper { high + off } else { low + off })
                .collect();
            let landing = |(depth, width): (f64, f64)| Some((1.0 + depth, 1.2 + width));
            let stairs = Stairs::default()
                .flight(wide_flight("f", &heights, 0.0, 1.2 + width))
                .landing("f", WalkingEnd::FlightBottom, "slab", landing(ends[0]))
                .landing("f", WalkingEnd::FlightTop, "slab", landing(ends[1]));
            let total: f64 = heights.iter().sum();
            let parameters = vec![
                ("riser_minimum", metres(low)),
                ("riser_maximum", metres(high)),
                ("riser_tolerance", metres((high - low + apart).max(0.0))),
                ("going_minimum", metres(0.28 + going)),
                ("step_length_minimum", metres(2.0 * low + 0.28 + step)),
                ("maximum_rise", metres(total + rise)),
                ("width_minimum", metres(1.2)),
                ("landing_objects", slabs()),
                ("landing_depth_minimum", metres(1.0)),
                ("landing_width_minimum", metres(1.2)),
                ("landing_at_least_walking_width", boolean(true)),
            ];
            check_stairs(Model::default().object("f", "flight").object("slab", "slab"), stairs, parameters);

            let limit = f64::from(degree).to_radians();
            let [first, second] = [angles[0], angles[1]].map(|(share, flat)| limit * (1.0 + share) + flat);
            for name in ["winder_angle_minimum", "winder_angle_maximum"] {
                check_stairs(
                    Model::default().object("winder", "flight"),
                    Stairs::default().parts("winder", winding([first, second])),
                    vec![(name, ParameterValue::Quantity { value: limit, unit: "rad".into() })],
                );
            }
        }
    }
}
